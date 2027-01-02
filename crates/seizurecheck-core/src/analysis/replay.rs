//! Exact pattern results for the frames whose pattern bounds were inconclusive, without
//! measuring the whole video again.
//!
//! From the first inconclusive frame on, the fast pass holds back every frame's bound results
//! and hands them to the rule sets in frame order. It also notes restart frames: frames from
//! which a fresh detailed pattern pass measures the same patterns as one that started at the
//! first frame. Once the video has been read, the caller reads each stretch from the restart
//! before an inconclusive frame through the frame after the last inconclusive one again, a
//! detailed pattern pass measures it, and the rule sets take its patterns for the inconclusive
//! frames. When a stretch ends without them, the analysis stays unsettled and the caller reads
//! the whole video in full detail.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
#[cfg(test)]
use std::sync::atomic::AtomicU64;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::thread;

use super::pattern_async::BoundStageSnapshot;
use super::rendezvous::Rendezvous;
use super::rule_state::{RuleState, frame_pixels};
use super::stages::VideoWide;
use super::{
    AnalysisError, Analyzer, BatchFrameAction, BatchReplayInput, FrameTime, measure_patterns,
    track_bounds,
};
use crate::bands::Bands;
use crate::frame::{Frame, FrameFormat, Timestamp};
use crate::pattern::{
    Band, BoundPlane, DetectorKey, Dropped, MOTION_WINDOW, OwnedMeasured, PatternDetector,
    PatternRuleState, PhaseState, PreScanScratch, ReplayBatchWorkerScratch, Timeline,
    WitnessStageSpec, clears_plateau, clears_plateau_slice, has_any_pattern_pixel_with_blocks,
    witness_frame_with_blocks, witness_frame_with_blocks_serial,
};
use crate::rule_set::{CriticalDifference, LenientReading, PatternRule, RuleSet};
use crate::viewing_condition::ViewingCondition;

/// Builds a fresh detailed pattern analyzer for one replay stretch using the caller-supplied
/// thread pool `bands`. When `trial` is `Some((from, restart))`, starts a validated trial pass
/// from `from` instead of `stretch_from`.
#[expect(
    clippy::too_many_arguments,
    reason = "shared builder for detailed pattern replay passes from a stretch or snapshot"
)]
fn fresh_pattern_pass_at(
    rule_sets: &[RuleSet],
    viewing_condition: ViewingCondition,
    format: FrameFormat,
    timeline: &Timeline,
    stretch_from: u32,
    stretch_restart: Option<&Arc<Restart>>,
    trial: Option<&(u32, Arc<Restart>)>,
    bands: Arc<Bands>,
) -> Option<Analyzer> {
    let mut fresh =
        Analyzer::new_patterns_only(rule_sets, viewing_condition, format, bands).ok()?;
    if let Some((from, restart)) = trial {
        fresh.take_over(restart)?;
        fresh.timeline = Some(timeline.first(*from - 1));
        for stage in &mut fresh.patterns {
            if let Some(d) = &mut stage.detector {
                d.trial(*from);
            }
            stage.synced_with_peer = false;
            stage.synced_motion_with_peer = false;
            stage.last_frame_pair_identical = false;
        }
    } else {
        if let Some(restart) = stretch_restart {
            fresh.take_over(restart)?;
        }
        // At a verified restart point every detector starts completely empty, so detached peer
        // stages (e.g. NHK/JBA paired with ITU-R) start 100% synced with their peer.
        fresh.try_resync_pattern_peers();
        fresh.timeline = Some(timeline.first(stretch_from - 1));
    }
    Some(fresh)
}

fn fresh_pattern_pass_for(
    rule_sets: &[RuleSet],
    viewing_condition: ViewingCondition,
    format: FrameFormat,
    timeline: &Timeline,
    stretch: &Stretch,
    trial: Option<&(u32, Arc<Restart>)>,
    bands: Arc<Bands>,
) -> Option<Analyzer> {
    fresh_pattern_pass_at(
        rule_sets,
        viewing_condition,
        format,
        timeline,
        stretch.from,
        stretch.restart.as_ref(),
        trial,
        bands,
    )
}

/// Result of simulating `stretch_from..trial_from` stillness reference state from recorded presence
/// bits.
#[derive(Clone, Debug, PartialEq, Eq)]
enum TrialPrefix {
    /// Every active stage resolved its prefix without un-erased unknown frames before `start`:
    /// `safe_froms[i]..start` advances in memory and decoding starts at `start <= trial_from - 1`.
    Exact { safe_froms: Vec<u32>, start: u32 },
    /// At least one active stage had an un-erased unknown frame after its last proven empty gap,
    /// but every active stage has `safe_froms[i] > stretch_from`, so decoding starts at
    /// `start = min(safe_froms[active]).min(trial_from - 1)` and stage `i` skips pre-trial
    /// reference updates while `number < safe_froms[i]` (and `number + 1 < trial_from`).
    Truncated { safe_froms: Vec<u32>, start: u32 },
}

impl TrialPrefix {
    fn safe_froms(&self) -> &[u32] {
        match self {
            Self::Exact { safe_froms, .. } | Self::Truncated { safe_froms, .. } => safe_froms,
        }
    }

    const fn start(&self) -> u32 {
        match self {
            Self::Exact { start, .. } | Self::Truncated { start, .. } => *start,
        }
    }
}

/// Computes per-stage safe starting frames and the latest safe decode start (`<= trial_from - 1`)
/// for a trial pass starting at `trial_from`. Simulates `advance_reference`'s `latest`/`recent`
/// window using Pass 1's `presence` bits (plus any stretch-local witnessed entries), resetting
/// whenever a full `time_on_screen` gap of empty frames erases all earlier stillness state.
///
/// Returns [`TrialPrefix::Exact`] when every active stage resolves without un-erased unknown
/// frames, [`TrialPrefix::Truncated`] when an unknown frame remains after a proven empty gap that
/// still advances every active stage past `stretch_from`, or `None` when any active stage still
/// depends on `stretch_from`.
fn trial_prefix_start(
    timeline: &Timeline,
    patterns: &[super::PatternStage],
    presence: &[u16],
    local_presence: Option<&BTreeMap<u32, u16>>,
    stretch_from: u32,
    trial_from: u32,
) -> Option<TrialPrefix> {
    if patterns.len() > 8 {
        return None;
    }
    let default_start = trial_from.checked_sub(1)?;
    if default_start <= stretch_from {
        return None;
    }
    let mut safe_froms = vec![stretch_from; patterns.len()];
    let mut start = default_start;
    let mut any_unresolved = false;
    let mut any_active = false;
    let mut min_safe = u32::MAX;
    for (i, stage) in patterns.iter().enumerate() {
        if stage.detector.is_none() && stage.stand_in.is_none() {
            continue;
        }
        any_active = true;
        let span = stage.key.time_on_screen;
        let mut latest = 0_u32;
        let mut last_non_empty = 0_u32;
        let mut unresolved = false;
        let mut safe_from = stretch_from;
        let mut recent: VecDeque<u32> = VecDeque::new();
        for n in stretch_from..trial_from {
            let gap = timeline.oldest_within(n, span);
            let bits = local_presence
                .and_then(|m| m.get(&n).copied())
                .unwrap_or_else(|| presence.get(n as usize).copied().unwrap_or(0));
            let code = (bits >> (2 * i)) & 3;
            match code {
                2 => {
                    recent.clear();
                    latest = n;
                    last_non_empty = n;
                }
                1 => {}
                _ => {
                    recent.push_back(n);
                    last_non_empty = n;
                }
            }
            while recent.front().is_some_and(|&k| k + 1 < gap) {
                recent.pop_front();
            }
            if recent.len() > 32 {
                unresolved = true;
                recent.clear();
            }
            let held = latest != 0 && latest + 1 >= gap;
            if !held && !recent.is_empty() {
                unresolved = true;
                recent.clear();
            }
            // A full `time_on_screen` gap of proven-empty frames guarantees `!held` and
            // resets `trial.reference = 0`, erasing all earlier witness dependence.
            if last_non_empty + 1 < gap {
                unresolved = false;
                latest = 0;
                safe_from = n + 1;
            }
            if n + 1 == trial_from
                && let Some(&oldest_recent) = recent.front()
            {
                start = start.min(oldest_recent);
            }
        }
        if unresolved {
            any_unresolved = true;
        }
        safe_froms[i] = safe_from;
        min_safe = min_safe.min(safe_from);
    }
    if !any_active {
        return None;
    }
    if !any_unresolved {
        return (start > stretch_from).then_some(TrialPrefix::Exact { safe_froms, start });
    }
    if min_safe > stretch_from {
        let trunc_start = min_safe.min(default_start);
        return (trunc_start > stretch_from).then_some(TrialPrefix::Truncated {
            safe_froms,
            start: trunc_start,
        });
    }
    None
}

#[derive(Clone, Copy)]
pub(super) enum WindowEnd {
    Reading { near_eviction: bool },
    Finished(Option<Timestamp>),
}

/// The patterns one detailed measurement gave, per pattern stage measured, with the stage
/// each stage's rule sets read then.
#[derive(Debug)]
pub(super) struct Replayed {
    mapping: Vec<usize>,
    measured: Vec<(usize, OwnedMeasured)>,
}

impl Replayed {
    pub(super) const fn new(mapping: Vec<usize>) -> Self {
        Self {
            mapping,
            measured: Vec::new(),
        }
    }

    pub(super) fn keep(&mut self, stage: usize, measured: OwnedMeasured) {
        self.measured.push((stage, measured));
    }

    pub(super) fn is_empty(&self) -> bool {
        self.measured.is_empty()
    }

    fn number(&self) -> Option<u32> {
        self.measured.first().map(|(_, measured)| measured.number())
    }

    /// Hands the patterns to the rule sets, as the detailed pass does.
    fn track(&self, rules: &mut [RuleState], frame_pixels: u64, reported: bool) {
        for (index, measured) in &self.measured {
            let measured = measured.as_measured();
            for state in rules.iter_mut().filter_map(|rule| rule.pattern.as_mut()) {
                if self.mapping[state.detector] == *index {
                    state.track(&measured, frame_pixels, reported);
                }
            }
        }
    }
}

/// What a fresh detailed pattern pass takes over from the frames before it.
#[derive(Debug)]
pub(super) struct Restart {
    pub(super) photometries: Vec<VideoWide>,
    pub(super) ever_non_grey: bool,
    /// Per pattern stage: whether it has left its stand-in, and whether it still reads its
    /// peer's stillness and plateau.
    pub(super) stages: Vec<(bool, bool)>,
}

/// A non-repeated frame after the map history expired. Only the flat stripes still
/// need checking. Keep one candidate and pay for that check only if replay follows.
#[derive(Debug)]
struct Candidate {
    number: u32,
    before: Arc<Restart>,
    planes: Vec<(BoundPlane, CriticalDifference)>,
}

/// A frame waiting for the following picture or for its detailed measurement.
#[derive(Debug)]
struct Entry {
    number: u32,
    reported: bool,
    /// The bound results, or `None` while the frame waits for its detailed patterns.
    bounds: Option<Vec<(Dropped, u64, u64)>>,
}

/// Frames a detailed pattern pass measures again.
#[derive(Debug)]
struct Stretch {
    /// The first frame measured, which is frame 1 or a restart frame.
    from: u32,
    /// What the pass takes over, when it starts after frame 1.
    restart: Option<Arc<Restart>>,
    last_inconclusive: u32,
    /// Progressively earlier trial starting points (shortest first) to validate before falling
    /// back to `from`.
    trials: Vec<(u32, Arc<Restart>)>,
    /// The frames read again, from 1 and inclusive: the one before `from` too, for the
    /// luminance it is compared with.
    read: Option<(u32, u32)>,
    /// True once this stretch can no longer start or resume from the in-memory picture window
    /// and is deferred to post-Pass-1 replay so later stretches are never head-of-line blocked.
    window_skipped: bool,
}

#[derive(Debug)]
struct Run {
    analyzer: Box<Analyzer>,
    kept: Vec<Replayed>,
    expected: u32,
}

type StagePhaseTuple = (DetectorKey, Band, Option<(usize, u32)>, PhaseState);

/// The lightweight stillness-phase checkpoint at the trailing edge of the source picture window.
#[derive(Debug)]
struct Checkpoint {
    from: u32,
    next: u32,
    /// Per pattern stage: `(key, band, optional (peer_index, cutoff), state)`.
    stages: Vec<StagePhaseTuple>,
    /// Ring of recent `(next, Vec<PhaseState>)` snapshots taken every ~48 frames (max 16 entries)
    /// so `resume_phase_core` can fall back to an earlier trial (`trial_from <= self.next`) after
    /// `win_retry` pops `trials[0]`.
    snapshots: VecDeque<(u32, Vec<PhaseState>)>,
    scratch: PreScanScratch,
}

impl Checkpoint {
    const SNAPSHOT_STRIDE: u32 = 48;
    const MAX_SNAPSHOTS: usize = 16;

    fn record_snapshot(&mut self) {
        if self.next == 0 {
            return;
        }
        if self.snapshots.back().is_some_and(|(n, _)| *n == self.next) {
            return;
        }
        let states: Vec<PhaseState> = self.stages.iter().map(|(_, _, _, s)| s.clone()).collect();
        if self.snapshots.len() >= Self::MAX_SNAPSHOTS {
            self.snapshots.pop_front();
        }
        self.snapshots.push_back((self.next, states));
    }

    fn maybe_record_snapshot(&mut self) {
        if self
            .snapshots
            .back()
            .is_none_or(|(prev, _)| self.next >= prev.saturating_add(Self::SNAPSHOT_STRIDE))
        {
            self.record_snapshot();
        }
    }

    fn prune_snapshots(&mut self, oldest: u32) {
        while self.snapshots.front().is_some_and(|(n, _)| *n < oldest) {
            self.snapshots.pop_front();
        }
    }

    #[cfg(test)]
    fn can_resume(&self, stretch_from: u32, trial_from: u32, oldest: u32) -> bool {
        if self.from != stretch_from {
            return false;
        }
        if self.next >= oldest
            && self.next < trial_from
            && self.stages.iter().all(|(_, _, _, s)| !s.failed)
        {
            return true;
        }
        self.snapshots
            .iter()
            .rev()
            .any(|(n, states)| *n >= oldest && *n < trial_from && states.iter().all(|s| !s.failed))
    }

    fn select_for(
        &self,
        stretch_from: u32,
        trial_from: u32,
        oldest: u32,
    ) -> Option<(u32, Vec<&PhaseState>)> {
        if self.from != stretch_from {
            return None;
        }
        if self.next >= oldest
            && self.next < trial_from
            && self.stages.iter().all(|(_, _, _, s)| !s.failed)
        {
            return Some((
                self.next,
                self.stages.iter().map(|(_, _, _, s)| s).collect(),
            ));
        }
        for (n, states) in self.snapshots.iter().rev() {
            if *n >= oldest && *n < trial_from && states.iter().all(|s| !s.failed) {
                return Some((*n, states.iter().collect()));
            }
        }
        None
    }
}

/// Retained sampled-frame luminance plane and metadata for retroactive verification.
pub(super) type PendingSampledStage = (usize, BoundPlane, Arc<Vec<(u32, u32)>>, (u32, u32));

/// One sampled frame held briefly (`< time_on_screen`) until the next unsampled checkpoint
/// certifies that no `UncountedPattern` warning can span across it. Only stages whose
/// sampled bound returned `UnderCovered` retain their luminance plane for retroactive
/// exact-`Dropped` verification.
#[derive(Debug)]
pub(super) struct PendingSampled {
    pub(super) number: u32,
    pub(super) unverified_mask: u8,
    pub(super) stages: Vec<Option<PendingSampledStage>>,
}

/// The bound results held back and what is needed to measure the inconclusive frames.
#[derive(Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent replay ledger exactness, failure, retry, and dropped-span flags"
)]
pub(super) struct Ledger {
    rule_sets: Vec<RuleSet>,
    viewing_condition: ViewingCondition,
    /// A repeat can establish a held pattern on the preceding picture.
    pending: Option<Entry>,
    backlog: VecDeque<Entry>,
    replayed: BTreeMap<u32, Replayed>,
    stretches: Vec<Stretch>,
    /// The stretch being read again.
    next: usize,
    run: Option<Run>,
    phase: Option<Checkpoint>,
    /// The newest restart frame and what a pass from it takes over.
    restart: Option<(u32, Arc<Restart>)>,
    candidate: Option<Candidate>,
    /// The first frame of the newest unbroken run of frames without a pattern pixel.
    empty_from: Option<u32>,
    /// What a pass from the frame after the newest one applied takes over.
    previous: Option<Arc<Restart>>,
    /// When the last frame stops being shown, where the file states it.
    stated: Option<Timestamp>,
    /// Effective final timestamp used by a completed detailed measurement.
    measured_end: Option<i128>,
    failed: bool,
    /// Two bits per stage and picture record empty maps and known sightings.
    presence: Vec<u16>,
    retry: bool,
    exact: bool,
    /// How many frames the detailed pass read from the latest frames in memory. A frame that it reads
    /// again with a longer history counts again.
    read_from_memory: u64,
    recent: VecDeque<(u32, Arc<Restart>)>,
    /// Sampled frames awaiting the next unsampled checkpoint for `UncountedPattern` exactness.
    pub(super) sampled_pending: VecDeque<PendingSampled>,
    /// Bitmask of the stages whose detector may keep a bound of the previous frame that hides
    /// dropped pixels over a limit.
    pub(super) last_unverified_mask: u8,
    /// The dropped pixels of the previous frame, for each stage that had them counted exactly after
    /// its detector set the bound.
    pub(super) exact_dropped: [Option<Dropped>; 8],
    /// Exact consumption-side state: true after any `triggers_retro` frame until a clean
    /// (`!triggers_retro`) frame completes and closes the span.
    pub(super) in_dropped_span: bool,
    /// Number of consecutive completed `triggers_retro` frames, gating the submission-side
    /// `pattern_need_clean_checkpoint` hysteresis heuristic.
    pub(super) consecutive_retro: u32,
    /// Warm reusable `PreScanScratch` pool shared by `exact_dropped_for_stage` and `mature_pixels`
    /// to eliminate repeated 16-30 MiB OS allocations during `apply_prescanned_pattern_frame`.
    pub(super) bound_scratches: Vec<PreScanScratch>,
    #[cfg(test)]
    last_par_splits: u64,
    /// How many frames the bounds left for the detailed pass, for the tests.
    #[cfg(test)]
    inconclusive: u64,
}

impl Ledger {
    /// How many frames the detailed pass read from the latest frames in memory.
    pub(super) fn read_from_memory(&self) -> u64 {
        self.read_from_memory
    }

    pub(super) fn detailed_run(&self) -> bool {
        self.pending.is_none()
            && self.backlog.len() >= 3
            && self
                .backlog
                .iter()
                .rev()
                .take(3)
                .all(|e| e.bounds.is_none())
    }

    /// Most recent settled restart or candidate checkpoint frame number (`0` when none).
    pub(super) fn last_checkpoint_frame(&self) -> u32 {
        self.candidate
            .as_ref()
            .map(|c| c.number)
            .or_else(|| self.restart.as_ref().map(|r| r.0))
            .unwrap_or(0)
    }

    /// Gate exact zero-pattern proof (`needs_empty_proof`) to unsettled `empty_from` streaks
    /// (stopping as soon as a checkpoint settles) or periodic 24-frame duty windows once 200+
    /// frames have passed since the last checkpoint.
    pub(super) fn needs_empty_proof_at(&self, number: u32) -> bool {
        let last_cp = self.last_checkpoint_frame();
        self.empty_from.is_some_and(|from| last_cp < from)
            || (number.saturating_sub(last_cp) >= 200 && (number % 160) < 24)
    }

    /// On long textured stretches that have gone 240+ frames without any restart checkpoint,
    /// temporarily disable sampled-line skipping during the narrow `needs_empty_proof` window
    /// so `want_edge_cache` / `sparse_presence` can establish a restart and record known presence.
    #[cfg(test)]
    pub(super) fn force_unsampled_for_empty_proof(&self, number: u32) -> bool {
        let last_cp = self.last_checkpoint_frame();
        number.saturating_sub(last_cp) >= 240 && self.needs_empty_proof_at(number)
    }

    #[cfg(test)]
    pub(super) fn presence_at(&self, number: u32) -> u16 {
        self.presence.get(number as usize).copied().unwrap_or(0)
    }

    fn active_window_stretch_index(&self) -> Option<usize> {
        self.stretches.iter().position(|s| !s.window_skipped)
    }

    /// Keep a 32-frame history once a stretch reaches ~2 s (`48` frames) so stationary
    /// 25%..40% patterns can be certified in Pass 1 without triggering a replay. A stretch
    /// we already have to replay still needs its past.
    pub(super) fn worth_probing(&self, number: u32) -> bool {
        let from = self
            .candidate
            .as_ref()
            .map(|c| c.number)
            .or_else(|| self.restart.as_ref().map(|r| r.0))
            .unwrap_or(1);
        number.saturating_sub(from) >= 48
            && self
                .stretches
                .last()
                .is_none_or(|s| s.last_inconclusive < from)
    }

    /// Wait one picture before accepting a bound, even for an empty map.
    pub(super) fn hold(
        &mut self,
        number: u32,
        reported: bool,
        bounds: Option<Vec<(Dropped, u64, u64)>>,
    ) {
        let entry = Entry {
            number,
            reported,
            bounds,
        };
        if entry.bounds.is_some() {
            self.pending = Some(entry);
        } else {
            self.note_inconclusive(number);
            self.backlog.push_back(entry);
        }
    }

    fn release_previous(&mut self, may_be_held: bool) {
        if let Some(mut entry) = self.pending.take() {
            if may_be_held {
                entry.bounds = None;
                self.note_inconclusive(entry.number);
            }
            self.backlog.push_back(entry);
        }
    }

    fn note_inconclusive(&mut self, number: u32) {
        #[cfg(test)]
        {
            self.inconclusive += 1;
        }
        let (from, restart) = self.restart.as_ref().map_or((1, None), |(from, restart)| {
            (*from, Some(Arc::clone(restart)))
        });
        // A stretch that would read a frame the one before reads goes on instead: one pass
        // reads each frame once, and a longer detailed pass gives the same patterns.
        if let Some(last) = self.stretches.last_mut()
            && (last.from == from || from <= last.last_inconclusive + 2)
        {
            last.last_inconclusive = number;
            return;
        }
        // Leave room for a gap in every tile and two full turn memories, with progressively
        // wider fallback trials before replaying from `from`.
        let mut trials = Vec::new();
        for &(min_span, dist) in &[(400_u32, 132_u32), (700, 400), (1_300, 900)] {
            if number > from + min_span
                && let Some(found) = self
                    .recent
                    .iter()
                    .rev()
                    .find(|(k, _)| *k + dist <= number && *k > from)
                && trials.last().is_none_or(|(prev_k, _)| *prev_k != found.0)
            {
                trials.push(found.clone());
            }
        }
        self.stretches.push(Stretch {
            trials,
            from,
            restart,
            last_inconclusive: number,
            read: None,
            window_skipped: false,
        });
    }

    /// Updates `bounds[stage].0` for frame `number` (in `pending` or `backlog`) after
    /// retroactive exact-`Dropped` verification of a sampled frame.
    pub(super) fn patch_dropped(&mut self, number: u32, stage: usize, dropped: Dropped) {
        if let Some(entry) = self.pending.as_mut()
            && entry.number == number
        {
            if let Some(bounds) = entry.bounds.as_mut()
                && let Some(slot) = bounds.get_mut(stage)
            {
                slot.0 = dropped;
            }
            return;
        }
        if let Some(front) = self.backlog.front()
            && let Some(offset) = number
                .checked_sub(front.number)
                .and_then(|o| usize::try_from(o).ok())
            && let Some(entry) = self.backlog.get_mut(offset)
            && entry.number == number
            && let Some(bounds) = entry.bounds.as_mut()
            && let Some(slot) = bounds.get_mut(stage)
        {
            slot.0 = dropped;
        }
    }

    /// Returns the stored `dropped.either` for `(number, stage)` if present in `pending`/`backlog`.
    pub(super) fn stored_dropped_either(&self, number: u32, stage: usize) -> u64 {
        if let Some(entry) = self.pending.as_ref()
            && entry.number == number
        {
            return entry
                .bounds
                .as_ref()
                .and_then(|b| b.get(stage))
                .map_or(0, |slot| slot.0.either);
        }
        if let Some(front) = self.backlog.front()
            && let Some(offset) = number
                .checked_sub(front.number)
                .and_then(|o| usize::try_from(o).ok())
            && let Some(entry) = self.backlog.get(offset)
            && entry.number == number
        {
            return entry
                .bounds
                .as_ref()
                .and_then(|b| b.get(stage))
                .map_or(0, |slot| slot.0.either);
        }
        0
    }

    /// Drains all held `sampled_pending` entries and returns their retained `(photometry, plane)`
    /// buffers for recycling.
    pub(super) fn flush_sampled_pending(&mut self) -> Vec<(usize, BoundPlane)> {
        let mut out = Vec::new();
        for item in self.sampled_pending.drain(..) {
            for (photometry, plane, _, _) in item.stages.into_iter().flatten() {
                out.push((photometry, plane));
            }
        }
        out
    }

    /// Whether `ledger` currently has any open replay stretches.
    pub(super) fn has_stretches(&self) -> bool {
        !self.stretches.is_empty()
    }

    /// Last frame number whose inconclusive status (`bounds.is_none()`) is finalized in `backlog`
    /// and can no longer be flipped by a subsequent repeating frame.
    fn finalized_frame(&self) -> u32 {
        if let Some(pending) = &self.pending {
            pending.number.saturating_sub(1)
        } else if let Some(back) = self.backlog.back() {
            back.number
        } else {
            0
        }
    }

    /// The last frame that the replay from memory may read of a stretch that is still open, when
    /// `frames` frames were taken in. The patterns of a frame are measured only if the frame waits
    /// for them when it is read, so a frame can't be read before that is decided. Its bounds can come
    /// many frames later than the frame itself.
    fn last_to_read(&self, stretch: &Stretch, frames: u32) -> u32 {
        (stretch.last_inconclusive + 1)
            .min(frames.saturating_sub(1))
            .min(self.finalized_frame())
    }

    /// Promotes a deferred restart candidate before window eviction can discard its predecessor.
    fn promote_candidate(&mut self, oldest: u32, bands: &Bands) {
        if self.stretches.is_empty()
            && self.restart.as_ref().is_none_or(|(n, _)| *n < oldest + 48)
            && let Some(c) = self.candidate.take()
            && c.planes
                .iter()
                .all(|(plane, critical)| clears_plateau(plane, *critical, bands))
        {
            self.restart = Some((c.number, c.before));
        }
    }

    /// Drops stretches that are already closed and have no unsettled frames in `backlog`.
    fn prune_closed_settled(&mut self, timeline_frames: u32, frames: u32) {
        let mut idx = 0;
        while idx < self.stretches.len() {
            let stretch = &self.stretches[idx];
            let raw_last = (stretch.last_inconclusive + 1).min(timeline_frames);
            let closed = raw_last <= frames
                && (idx + 1 < self.stretches.len()
                    || self
                        .restart
                        .as_ref()
                        .is_some_and(|(at, _)| *at > stretch.last_inconclusive + 2));
            if closed && !self.stretch_has_pending(stretch) {
                let was_active = self.active_window_stretch_index() == Some(idx);
                self.stretches.remove(idx);
                if was_active {
                    self.run = None;
                }
                self.next = 0;
            } else {
                idx += 1;
            }
        }
    }

    /// Whether `backlog` still has at least one entry that would block `drain_ledger`.
    fn has_unsettled_backlog(&self) -> bool {
        if !self.sampled_pending.is_empty() {
            return !self.backlog.is_empty();
        }
        self.backlog
            .iter()
            .any(|entry| entry.bounds.is_none() && !self.replayed.contains_key(&entry.number))
    }

    /// Whether `stretch` still has at least one inconclusive frame in `backlog` that has not
    /// already been supplied in `replayed`.
    fn stretch_has_pending(&self, stretch: &Stretch) -> bool {
        self.backlog.iter().any(|entry| {
            entry.bounds.is_none()
                && entry.number >= stretch.from
                && entry.number <= stretch.last_inconclusive
                && !self.replayed.contains_key(&entry.number)
        })
    }

    /// The first frame from `from` to `last` that waits for its detailed patterns and has none yet.
    /// `from` is where the stretch being read begins: an earlier stretch can still wait too, for
    /// frames this reading doesn't reach.
    fn first_waiting(&self, from: u32, last: u32) -> Option<u32> {
        self.backlog
            .iter()
            .map(|entry| (entry.number, entry.bounds.is_none()))
            .find(|&(number, waits)| {
                waits && (from..=last).contains(&number) && !self.replayed.contains_key(&number)
            })
            .map(|(number, _)| number)
    }

    /// Drops stretches whose inconclusive frames were already replayed (e.g. by `use_window`),
    /// preventing post-Pass-1 replay from decoding and replaying settled stretches a second time.
    fn prune_settled_stretches(&mut self) {
        let backlog = &self.backlog;
        let replayed = &self.replayed;
        self.stretches.retain(|stretch| {
            backlog.iter().any(|entry| {
                entry.bounds.is_none()
                    && entry.number >= stretch.from
                    && entry.number <= stretch.last_inconclusive
                    && !replayed.contains_key(&entry.number)
            })
        });
    }

    /// Whether frame `number` waits for its detailed patterns.
    fn waits_for(&self, number: u32) -> bool {
        let Some(front) = self.backlog.front() else {
            return false;
        };
        number
            .checked_sub(front.number)
            .and_then(|offset| self.backlog.get(usize::try_from(offset).ok()?))
            .is_some_and(|entry| entry.number == number && entry.bounds.is_none())
    }
}

/// The last frame so far of a pattern failure that is still open, for the still frame of its end.
/// Only a later frame tells whether the failure ended with it. Holds one frame at a time.
#[derive(Debug, Default)]
struct LastPatternFrame(Option<(u32, Arc<Frame>)>);

impl LastPatternFrame {
    /// Keeps `frame`, number `number`, when a failure that is still open reaches it.
    fn hold<'r>(
        &mut self,
        mut patterns: impl Iterator<Item = &'r PatternRuleState>,
        number: u32,
        frame: &Arc<Frame>,
    ) {
        if patterns.any(|pattern| pattern.may_end_at(number)) {
            self.0 = Some((number, Arc::clone(frame)));
        }
    }

    /// The frame kept, once a failure has ended with it.
    fn ended<'r>(
        &mut self,
        mut patterns: impl Iterator<Item = &'r PatternRuleState>,
    ) -> Option<(u32, Arc<Frame>)> {
        let &(number, _) = self.0.as_ref()?;
        patterns
            .any(|pattern| pattern.ended_at(number))
            .then(|| self.0.take())
            .flatten()
    }

    /// The frame kept, where no frame follows and a failure ends with it.
    fn finish<'r>(
        &mut self,
        mut patterns: impl Iterator<Item = &'r PatternRuleState>,
    ) -> Option<(u32, Arc<Frame>)> {
        self.0.take().filter(|&(number, _)| {
            patterns.any(|pattern| pattern.ended_at(number) || pattern.may_end_at(number))
        })
    }
}

/// Finds the pattern failures in the detailed results of a stretch, for the still frames of their
/// first and last frames. It reads the results as they arrive, with rules of its own: the rule sets
/// may take them only once an earlier stretch is measured, and the frames have left the memory by
/// then.
#[derive(Debug)]
pub(super) struct PatternStills {
    rules: Vec<PatternRuleState>,
    last_tracked: Option<u32>,
    last_frame: LastPatternFrame,
}

impl PatternStills {
    /// `rules` have not seen a frame yet.
    fn new(rules: Vec<PatternRuleState>) -> Self {
        Self {
            rules,
            last_tracked: None,
            last_frame: LastPatternFrame::default(),
        }
    }

    /// Takes the `item` of frame `measured`, and hands out `frame` when a failure starts with it
    /// and an earlier frame when a failure ended with that.
    fn observe(
        &mut self,
        measured: u32,
        item: &Replayed,
        reported: bool,
        frame_pixels: u64,
        frame: Option<&Arc<Frame>>,
        hand_out: &mut dyn FnMut(u32, Arc<Frame>),
    ) {
        if let Some(prev) = self.last_tracked
            && measured > prev + 1
        {
            for state in &mut self.rules {
                state.track_below_limits(prev + 1, Dropped::default(), 0, 0, frame_pixels, false);
            }
        }
        for (index, m) in &item.measured {
            let m = m.as_measured();
            for state in &mut self.rules {
                if item.mapping[state.detector] == *index {
                    state.track(&m, frame_pixels, reported);
                }
            }
        }
        self.last_tracked = Some(measured);
        if let Some((number, frame)) = self.last_frame.ended(self.rules.iter()) {
            hand_out(number, frame);
        }
        if let Some(frame) = frame {
            self.last_frame.hold(self.rules.iter(), measured, frame);
            let mut starts = self.rules.iter().flat_map(PatternRuleState::recent_starts);
            if starts.any(|start| start == measured) {
                hand_out(measured, Arc::clone(frame));
            }
        }
    }

    /// No result follows. A failure that is still open ends with its last frame.
    fn finish(mut self, hand_out: &mut dyn FnMut(u32, Arc<Frame>)) {
        if let Some((number, frame)) = self.last_frame.finish(self.rules.iter()) {
            hand_out(number, frame);
        }
    }
}

impl Analyzer {
    /// Holds back the bound results after an inconclusive frame instead of asking for the
    /// whole video in full detail, where a detailed pass over a stretch of it can follow.
    pub(super) fn enable_pattern_replay(
        &mut self,
        rule_sets: &[RuleSet],
        viewing_condition: ViewingCondition,
    ) {
        if self.async_pattern.is_none() || self.before_sdr_numbers.is_some() {
            return;
        }
        self.ledger = Some(Box::new(Ledger {
            rule_sets: rule_sets.to_vec(),
            viewing_condition,
            pending: None,
            backlog: VecDeque::new(),
            replayed: BTreeMap::new(),
            stretches: Vec::new(),
            next: 0,
            run: None,
            phase: None,
            restart: None,
            candidate: None,
            empty_from: None,
            previous: None,
            stated: None,
            measured_end: None,
            failed: false,
            presence: Vec::new(),
            retry: false,
            exact: true,
            read_from_memory: 0,
            recent: VecDeque::new(),
            sampled_pending: VecDeque::new(),
            last_unverified_mask: 0,
            exact_dropped: [None; 8],
            in_dropped_span: false,
            consecutive_retro: 0,
            bound_scratches: Vec::new(),
            #[cfg(test)]
            last_par_splits: 0,
            #[cfg(test)]
            inconclusive: 0,
        }));
        if self.limits.is_none() {
            let mut all = super::lazy_red_share::LazyRedShare::try_new_all(
                self.format.bit_depth.bits(),
                self.frame,
                &self.photometries,
                &self.red_detections,
                &self.red_cohorts,
                &self.countings,
                &self.rules,
            );
            let mut it = all.drain(..);
            self.lazy_red_share = it.next().map(Box::new);
            self.lazy_red_share_extra = it.next().map(Box::new);
        }
    }

    /// What a fresh detailed pattern pass from the next frame on takes over from the frames
    /// measured so far, when the analysis holds back bound results.
    pub(super) fn restart_after_newest(&self) -> Option<Arc<Restart>> {
        self.ledger.as_ref()?;
        Some(Arc::new(Restart {
            photometries: self
                .photometries
                .iter()
                .map(super::stages::PhotometryStage::video_wide)
                .collect(),
            ever_non_grey: self.ever_non_grey,
            stages: self
                .patterns
                .iter()
                .map(|stage| {
                    (
                        stage.stand_in.is_none() && stage.peer.is_some(),
                        stage.synced_with_peer,
                    )
                })
                .collect(),
        }))
    }

    /// Notes whether frame `number`, whose bounds were just applied, is a restart frame.
    ///
    /// A detector started fresh at such a frame keeps what one running from the first frame
    /// keeps. The frame has an empty map and clears the plateau runs and claims of every
    /// active detector. It must also break any repeat that reuses a map or a held observation.
    /// An empty tile forgets its retained turns immediately. Once the last held pixel
    /// expires, stillness clears its readings too. Only the motion window and the time
    /// on screen have to elapse. `after` is what a pass from the next frame takes over.
    pub(super) fn note_restart(
        &mut self,
        number: u32,
        snapshots: &[BoundStageSnapshot],
        certified: bool,
        after: Option<Arc<Restart>>,
        extra_presence: u16,
    ) {
        let Some(ledger) = self.ledger.as_deref_mut() else {
            return;
        };
        let timeline = self
            .timeline
            .as_ref()
            .expect("timeline holds every submitted frame");
        note_restart_parts(
            ledger,
            timeline,
            &self.patterns,
            self.format,
            &self.bands,
            number,
            snapshots,
            certified,
            after,
            extra_presence,
        );
    }
}

/// Disjoint-borrow implementation of [`Analyzer::note_restart`] so pattern bound
/// application can overlap Phase 1b and next-batch Phase 1 inside `bands.join`.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "disjoint Analyzer fields for concurrent pattern bound commit and Pass-1 presence recording"
)]
pub(super) fn note_restart_parts(
    ledger: &mut Ledger,
    timeline: &Timeline,
    patterns: &[super::PatternStage],
    format: crate::frame::FrameFormat,
    bands: &crate::bands::Bands,
    number: u32,
    snapshots: &[BoundStageSnapshot],
    certified: bool,
    after: Option<Arc<Restart>>,
    extra_presence: u16,
) {
    let active = patterns
        .iter()
        .zip(snapshots)
        .filter_map(|(stage, snap)| stage.detector.as_ref().map(|d| (stage, d, snap)));
    if let Some(before) = ledger.previous.as_ref()
        && format.width <= 1920
        && format.height <= 1080
        && format.bit_depth.bits() == 8
        && active.clone().all(|(_, _, snap)| !snap.repeated)
    {
        ledger.recent.push_back((number, Arc::clone(before)));
    }
    while ledger
        .recent
        .front()
        .is_some_and(|(k, _)| *k + 1_100 < number)
    {
        ledger.recent.pop_front();
    }
    let mut presence = 0_u16;
    let count = patterns.len().min(8);
    let prev_presence = if number > 1 {
        ledger
            .presence
            .get((number - 1) as usize)
            .copied()
            .unwrap_or(0)
    } else {
        0
    };
    for (i, stage) in patterns.iter().take(count).enumerate() {
        let shift = i * 2;
        let mut bits = if let Some(detector) =
            &patterns[stage.stand_in.map_or(i, |other| other.index)].detector
            && let Some(mapped) = detector.bound_presence(number)
        {
            1 + u16::from(mapped)
        } else {
            0
        };
        if bits == 0 {
            bits = (extra_presence >> shift) & 3;
        }
        if bits == 0
            && let Some(snap) = snapshots.get(i)
        {
            if !stage
                .key
                .critical_difference
                .has_possible_edge(snap.range.0, snap.range.1)
            {
                bits = 1;
            } else if snap.repeated {
                bits = (prev_presence >> shift) & 3;
            }
        }
        presence |= bits << shift;
    }
    // Propagate any newly-resolved presence bits across agreeing within-frame peers and
    // stand-ins (e.g. a follower whose leader proved empty before an unrelated stage went
    // unresolved).
    for (i, stage) in patterns.iter().take(count).enumerate() {
        let shift = i * 2;
        if ((presence >> shift) & 3) != 0 {
            continue;
        }
        let src = if let Some(si) = stage.stand_in {
            Some(si.index)
        } else {
            snapshots.get(i).and_then(|s| s.peer_index)
        };
        if let Some(p) = src
            && p < 8
        {
            let p_bits = (presence >> (p * 2)) & 3;
            if p_bits != 0 {
                presence |= p_bits << shift;
            }
        }
    }
    if presence != 0 {
        ledger.presence.resize(number as usize + 1, 0);
        ledger.presence[number as usize] = presence;
    }
    let empty = certified
        && active
            .clone()
            .all(|(_, detector, _)| detector.bound_map_empty(number));
    if empty {
        let from = *ledger.empty_from.get_or_insert(number);
        let settled = std::iter::once(MOTION_WINDOW)
            .chain(active.clone().map(|(stage, _, _)| stage.key.time_on_screen))
            .all(|span| from < timeline.oldest_within(number, span));
        if settled
            && active.clone().all(|(_, _, snap)| !snap.repeated)
            && let Some(before) = ledger.previous.take()
        {
            let mut planes: Vec<(BoundPlane, CriticalDifference)> = Vec::new();
            for (stage, _, snap) in active {
                let critical = stage.key.critical_difference;
                if critical.has_possible_edge(snap.range.0, snap.range.1) {
                    let id = snap.luminance.id();
                    if !planes.iter().any(|(p, c)| p.id() == id && *c == critical) {
                        planes.push((snap.luminance.clone(), critical));
                    }
                }
            }
            if planes.is_empty() {
                ledger.restart = Some((number, before));
                ledger.candidate = None;
            } else {
                ledger.candidate = Some(Candidate {
                    number,
                    before,
                    planes,
                });
            }
        }
    } else {
        ledger.empty_from = None;
        if !certified
            && let Some(candidate) = ledger.candidate.take()
            && candidate
                .planes
                .iter()
                .all(|(plane, critical)| clears_plateau(plane, *critical, bands))
        {
            ledger.restart = Some((candidate.number, candidate.before));
        }
    }
    // An inconclusive repeat can establish a hold on the preceding picture.
    // Include that picture in replay from the same restart as the repeat.
    ledger.release_previous(!certified && snapshots.iter().any(|snap| snap.repeated));
    ledger.previous = after;
}

impl Analyzer {
    // The clock of the stillness test survives a long shot. Advance it
    // before the oldest pictures leave memory, using the same witnesses
    // as ordinary replay. Unknown maps stay in the exposure window.
    fn roll_phase(&mut self, pictures: &VecDeque<Arc<Frame>>, oldest: u32) -> Option<()> {
        let timeline = self.timeline.as_ref()?;
        let ledger = self.ledger.as_mut()?;
        let photometers: Vec<Arc<crate::photometry::Photometer>> = self
            .photometries
            .iter()
            .map(|p| Arc::clone(&p.photometer))
            .collect();
        roll_phase_parts(
            ledger,
            timeline,
            &self.patterns,
            &photometers,
            self.format,
            &self.bands,
            pictures,
            oldest,
        )
    }

    fn resume_phase(&self, oldest: u32) -> Option<Run> {
        let ledger = self.ledger.as_ref()?;
        let timeline = self.timeline.as_ref()?;
        resume_phase_parts(ledger, timeline, self.format, &self.bands, oldest)
    }

    /// Screens and certifies deferred `RedShare` candidate frames online from
    /// the retained in-memory `pictures` window before eviction.
    pub(super) fn certify_lazy_red_from_window(&mut self, pictures: &VecDeque<Arc<Frame>>) {
        if let Some(mut lazy) = self.lazy_red_share.take() {
            lazy.certify_online_from_window(
                pictures,
                self.frames,
                &self.rules,
                self.gate,
                &self.bands,
            );
            self.lazy_red_share = Some(lazy);
        }
        if let Some(mut extra) = self.lazy_red_share_extra.take() {
            extra.certify_online_from_window(
                pictures,
                self.frames,
                &self.rules,
                self.gate,
                &self.bands,
            );
            self.lazy_red_share_extra = Some(extra);
        }
    }

    /// Replay frames before they leave the window. An open stretch keeps
    /// its detector until a later restart rules out further extensions.
    pub(super) fn use_window(
        &mut self,
        pictures: &VecDeque<Arc<Frame>>,
        end: WindowEnd,
        capture: &mut dyn FnMut(u64, &Frame),
    ) {
        if matches!(end, WindowEnd::Reading { .. }) && frame_pixels(self.frame) > 500_000 {
            return;
        }
        let mut last_captured: Option<u64> = None;
        let mut emit = |frame_idx: u64, frame: &Frame| {
            if last_captured != Some(frame_idx) {
                last_captured = Some(frame_idx);
                capture(frame_idx, frame);
            }
        };
        self.join_async_window();
        if matches!(end, WindowEnd::Finished(_))
            && let Some(ledger) = self.ledger.as_mut()
        {
            for (photometry, plane) in ledger.flush_sampled_pending() {
                self.photometries[photometry].recycle_bound_plane(plane);
            }
        }
        for (frame_idx, frame) in self.take_replay_captures() {
            emit(frame_idx, &frame);
        }
        let Some(ledger) = &mut self.ledger else {
            return;
        };
        // A window can retry from retained pictures without a second read.
        // A caller supplying pictures must opt into retries separately.
        let exact = ledger.exact;
        ledger.exact = false;
        self.read_window(pictures, end, &mut emit);
        if matches!(end, WindowEnd::Finished(_))
            && let Some(timeline) = &self.timeline
            && let Ok(committed) = u32::try_from(self.frames)
            && let Ok(buffered) = u32::try_from(pictures.len())
            && let Some(earlier) = committed.min(timeline.frames()).checked_sub(buffered)
        {
            for (frame_idx, pic) in self.drain_ledger_capturing(pictures, earlier + 1) {
                emit(frame_idx, &pic);
            }
        }
        if let Some(ledger) = &mut self.ledger {
            ledger.exact = exact;
        }
        if matches!(end, WindowEnd::Finished(_)) {
            if let Some(stills) = self.window_stills.take() {
                let gate = self.gate;
                stills.finish(&mut |number, frame| emit(gate.position(number), &frame));
            }
            if let Some(mut lazy) = self.lazy_red_share.take() {
                lazy.try_resolve_from_window(
                    pictures,
                    self.frames,
                    &mut self.rules,
                    &mut self.red_cohorts,
                    self.gate,
                    &self.bands,
                );
                if lazy.is_settled() {
                    lazy.release_pass1_buffers();
                }
                self.lazy_red_share = Some(lazy);
            }
            if let Some(mut extra) = self.lazy_red_share_extra.take() {
                extra.try_resolve_from_window(
                    pictures,
                    self.frames,
                    &mut self.rules,
                    &mut self.red_cohorts,
                    self.gate,
                    &self.bands,
                );
                if extra.is_settled() {
                    extra.release_pass1_buffers();
                }
                self.lazy_red_share_extra = Some(extra);
            }
        }
    }

    pub(super) fn release_window(&mut self) {
        self.join_async_window();
        if let Some(ledger) = &mut self.ledger {
            ledger.phase = None;
            ledger.run = None;
        }
    }

    /// Hands the results of a replay from memory to the rule sets, and returns the first and the last
    /// frame of each pattern failure in them that `pictures` holds, by zero-based position. Frame
    /// `oldest` is the first of `pictures`.
    pub(super) fn drain_ledger_capturing(
        &mut self,
        pictures: &VecDeque<Arc<Frame>>,
        oldest: u32,
    ) -> Vec<(u64, Arc<Frame>)> {
        let captured = self.stills_of_window(|number| {
            let index = usize::try_from(number.checked_sub(oldest)?).ok()?;
            pictures.get(index)
        });
        self.drain_ledger();
        captured
    }

    /// The first and the last frame of each pattern failure in the results that a replay from
    /// memory gave since the last call. Call it before the rule sets take these results.
    fn stills_of_window<'p>(
        &mut self,
        picture: impl Fn(u32) -> Option<&'p Arc<Frame>>,
    ) -> Vec<(u64, Arc<Frame>)> {
        let mut captured: Vec<(u64, Arc<Frame>)> = Vec::new();
        let (Some(ledger), Some(timeline)) = (self.ledger.as_deref(), self.timeline.as_ref())
        else {
            return captured;
        };
        let rules = &self.rules;
        let stills = self.window_stills.get_or_insert_with(|| {
            let patterns = rules.iter().filter_map(|rule| rule.pattern.as_ref());
            PatternStills::new(patterns.map(PatternRuleState::afresh).collect())
        });
        let gate = self.gate;
        let frame_pixels = frame_pixels(self.frame);
        let next = stills.last_tracked.map_or(0, |last| last + 1);
        for (&number, item) in ledger.replayed.range(next..) {
            let reported = gate.reports(FrameTime {
                frame: gate.position(number),
                timestamp: timeline.timestamp(number),
            });
            stills.observe(
                number,
                item,
                reported,
                frame_pixels,
                picture(number),
                &mut |number, frame| captured.push((gate.position(number), frame)),
            );
        }
        captured
    }

    #[expect(
        clippy::too_many_lines,
        reason = "synchronous window replay loop coordinates phase resume, batch replay, captures, and retries"
    )]
    fn read_window(
        &mut self,
        pictures: &VecDeque<Arc<Frame>>,
        end: WindowEnd,
        capture: &mut dyn FnMut(u64, &Frame),
    ) {
        let Some(timeline) = &self.timeline else {
            return;
        };
        let timeline_frames = timeline.frames();
        // Batched All-6 submits frames to `timeline` ahead of `on_frame` / `window.save`, so
        // `pictures.back()` corresponds to `self.frames`, not `timeline.frames()`.
        let Ok(committed) = u32::try_from(self.frames) else {
            return;
        };
        let frames = committed.min(timeline_frames);
        let Ok(buffered) = u32::try_from(pictures.len()) else {
            return;
        };
        let Some(earlier) = frames.checked_sub(buffered) else {
            return;
        };
        let oldest = earlier + 1;
        if matches!(
            end,
            WindowEnd::Reading {
                near_eviction: true
            }
        ) {
            self.roll_phase(pictures, oldest);
        }
        loop {
            let Some(ledger) = self.ledger.as_mut() else {
                return;
            };
            if ledger.failed {
                return;
            }
            let Some(idx) = ledger.active_window_stretch_index() else {
                return;
            };
            ledger.next = idx;
            let stretch = &ledger.stretches[idx];
            let first = stretch.from.saturating_sub(1).max(1);
            let raw_last = (stretch.last_inconclusive + 1).min(timeline_frames);
            let last = raw_last.min(frames);
            let closed = matches!(end, WindowEnd::Finished(_))
                || (raw_last <= frames
                    && (idx + 1 < ledger.stretches.len()
                        || ledger
                            .restart
                            .as_ref()
                            .is_some_and(|(at, _)| *at > stretch.last_inconclusive + 2)));
            if closed && !ledger.stretch_has_pending(stretch) {
                ledger.stretches.remove(idx);
                ledger.run = None;
                ledger.next = 0;
                continue;
            }
            let start = ledger.run.as_ref().map_or(first, |run| run.expected);
            if start > last {
                return;
            }
            if start < oldest {
                if ledger.run.is_some() {
                    ledger.run = None;
                    ledger.stretches[idx].window_skipped = true;
                    continue;
                }
                let Some(resumed) = self.resume_phase(oldest) else {
                    self.ledger.as_mut().unwrap().stretches[idx].window_skipped = true;
                    continue;
                };
                self.ledger.as_mut().unwrap().run = Some(resumed);
                continue;
            }
            if !closed && start > oldest + 64 {
                return;
            }
            let last = if closed {
                last
            } else {
                let last = ledger.last_to_read(stretch, frames);
                if last + 40 >= frames {
                    last.min(stretch.last_inconclusive)
                } else {
                    last
                }
            };
            if let WindowEnd::Finished(stated) = end {
                ledger.stated = stated;
            }
            ledger.stretches[idx].read = Some((first, if closed { last } else { u32::MAX }));
            let mut n = start;
            while n <= last {
                let batch_done = {
                    let Some(timeline) = self.timeline.as_ref() else {
                        break;
                    };
                    let Some(ledger) = self.ledger.as_mut() else {
                        break;
                    };
                    if ledger.failed || ledger.retry {
                        break;
                    }
                    replay_batch_into_parts(
                        ledger,
                        timeline,
                        self.format,
                        pictures,
                        oldest,
                        n,
                        last,
                    )
                };
                match batch_done {
                    None => {
                        if let Some(ledger) = self.ledger.as_mut() {
                            ledger.failed = true;
                            ledger.run = None;
                        }
                        break;
                    }
                    Some(consumed) if consumed > 0 => {
                        if let Some(ledger) = self.ledger.as_mut() {
                            ledger.read_from_memory += u64::from(consumed);
                        }
                        for (frame_idx, pic) in self.drain_ledger_capturing(pictures, oldest) {
                            capture(frame_idx, &pic);
                        }
                        n += consumed;
                        if self.ledger.as_ref().is_some_and(|l| l.failed || l.retry) {
                            break;
                        }
                    }
                    Some(_) => {
                        let offset = (n - oldest) as usize;
                        let window = Some((pictures, oldest));
                        for (frame_idx, pic) in self.replay_capturing(n, &pictures[offset], window)
                        {
                            capture(frame_idx, &pic);
                        }
                        if let Some(ledger) = self.ledger.as_mut() {
                            ledger.read_from_memory += 1;
                        }
                        if self.ledger.as_ref().is_some_and(|l| l.failed || l.retry) {
                            break;
                        }
                        n += 1;
                    }
                }
            }
            let ledger = self.ledger.as_mut().unwrap();
            if ledger.retry {
                ledger.retry = false;
                if !ledger.stretches[idx].trials.is_empty() {
                    ledger.stretches[idx].trials.remove(0);
                }
                continue;
            }
            if ledger.failed {
                return;
            }
            if !closed && (last > oldest + 64 || !ledger.backlog.is_empty()) {
                return;
            }
            ledger.stretches.remove(idx);
            ledger.run = None;
            ledger.next = 0;
        }
    }

    /// Returns the latest safe start frame when `stretch` has a trial start whose earlier
    /// `stretch.from .. start` prefix can advance reference state in memory from Pass 1's
    /// recorded presence bits without decoding those earlier frames.
    fn trial_prefix_end(&self, ledger: &Ledger, stretch: &Stretch) -> Option<u32> {
        if ledger.exact {
            return None;
        }
        let timeline = self.timeline.as_ref()?;
        let (trial_from, _) = stretch.trials.first()?;
        match trial_prefix_start(
            timeline,
            &self.patterns,
            &ledger.presence,
            None,
            stretch.from,
            *trial_from,
        ) {
            Some(TrialPrefix::Exact { start, .. }) => Some(start),
            Some(TrialPrefix::Truncated { .. }) | None => None,
        }
    }

    /// The stretches of frames to read again, from 1 and inclusive. `stated` is when the
    /// last frame stops being shown, where the file states it.
    pub(super) fn replay_stretches(&mut self, stated: Option<Timestamp>) -> Vec<(u32, u32)> {
        self.flush_async_pattern_bounds();
        self.release_window();
        let ledger_exact = self.ledger.as_ref().is_none_or(|l| l.exact);
        let mut lazy_out: Vec<(u32, u32)> = Vec::new();
        for lazy in [&mut self.lazy_red_share, &mut self.lazy_red_share_extra]
            .into_iter()
            .flatten()
        {
            lazy.ensure_planned(&mut self.rules, &mut self.red_cohorts, self.gate);
            if ledger_exact {
                lazy.promote_to_exact_pass();
            }
            let st = lazy.current_stretches();
            if !st.is_empty() {
                lazy_out = merge_sorted_stretches(&lazy_out, &st);
            }
        }
        let frames = self.timeline.as_ref().map_or(0, Timeline::frames);
        let Some(mut ledger) = self.ledger.take() else {
            return lazy_out;
        };
        ledger.prune_settled_stretches();
        let mut out = Vec::with_capacity(ledger.stretches.len());
        if !ledger.stretches.is_empty() {
            ledger.stated = stated;
            // An open window can have processed only the start of a stretch.
            // The caller gets the whole range, including the preceding picture.
            ledger.next = 0;
            for i in 0..ledger.stretches.len() {
                let first = self
                    .trial_prefix_end(&ledger, &ledger.stretches[i])
                    .unwrap_or_else(|| ledger.stretches[i].from.saturating_sub(1).max(1));
                let last = (ledger.stretches[i].last_inconclusive + 1).min(frames);
                let read = (first, last);
                ledger.stretches[i].read = Some(read);
                out.push(read);
            }
        }
        self.ledger = Some(ledger);
        merge_sorted_stretches(&out, &lazy_out)
    }

    /// How many frames the bounds left for the detailed pass so far.
    #[cfg(test)]
    pub(super) fn inconclusive_frames(&self) -> u64 {
        self.ledger.as_ref().map_or(0, |ledger| ledger.inconclusive)
    }

    /// Takes frame `number` again, for a stretch of [`Self::replay_stretches`].
    pub(super) fn replay(&mut self, number: u32, frame: &Frame) {
        let _ = self.replay_capturing(number, frame, None);
    }

    /// [`Self::replay`] and, for a replay from memory, [`Self::drain_ledger_capturing`] with its
    /// `window`.
    fn replay_capturing(
        &mut self,
        number: u32,
        frame: &Frame,
        window: Option<(&VecDeque<Arc<Frame>>, u32)>,
    ) -> Vec<(u64, Arc<Frame>)> {
        let mut captured = Vec::new();
        self.join_async_window();
        if let Some(mut ledger) = self.ledger.take() {
            let ledger_wants = !ledger.failed
                && !ledger.retry
                && ledger
                    .stretches
                    .get(ledger.next)
                    .and_then(|s| s.read)
                    .is_some_and(|(first, last)| number >= first && number <= last);
            if ledger_wants && self.replay_into(&mut ledger, number, frame).is_none() {
                ledger.failed = true;
                ledger.run = None;
            }
            self.ledger = Some(ledger);
            if ledger_wants {
                if let Some((pictures, oldest)) = window {
                    captured = self.drain_ledger_capturing(pictures, oldest);
                } else {
                    self.drain_ledger();
                }
            }
        }
        if let Some(mut lazy) = self.lazy_red_share.take() {
            lazy.feed_sequential_frame(
                number,
                frame,
                &mut self.rules,
                &mut self.red_cohorts,
                self.gate,
                &self.bands,
            );
            self.lazy_red_share = Some(lazy);
        }
        if let Some(mut extra) = self.lazy_red_share_extra.take() {
            extra.feed_sequential_frame(
                number,
                frame,
                &mut self.rules,
                &mut self.red_cohorts,
                self.gate,
                &self.bands,
            );
            self.lazy_red_share_extra = Some(extra);
        }
        captured
    }

    fn replay_into(&self, ledger: &mut Ledger, number: u32, frame: &Frame) -> Option<()> {
        let timeline = self.timeline.as_ref()?;
        replay_into_parts(
            ledger,
            timeline,
            &self.patterns,
            self.format,
            &self.bands,
            number,
            frame,
        )
    }
}

#[derive(Clone, Copy)]
enum PicWindow<'a> {
    Deque(&'a VecDeque<Arc<Frame>>),
    Slice(&'a [Arc<Frame>]),
}

impl<'a> PicWindow<'a> {
    fn len(self) -> usize {
        match self {
            Self::Deque(d) => d.len(),
            Self::Slice(s) => s.len(),
        }
    }

    fn get(self, idx: usize) -> Option<&'a Arc<Frame>> {
        match self {
            Self::Deque(d) => d.get(idx),
            Self::Slice(s) => s.get(idx),
        }
    }
}

#[derive(Clone, Copy)]
struct RollPatternMeta {
    key: DetectorKey,
    band: Band,
    peer: Option<(usize, u32)>,
}

struct PresenceSlice {
    base: usize,
    bits: Vec<u16>,
    updates: Vec<(u32, usize, bool)>,
}

impl PresenceSlice {
    fn from_ledger(presence: &[u16], base: u32, max_frame: u32) -> Self {
        let base_idx = base as usize;
        let end_idx = (max_frame as usize).saturating_add(1);
        let len = end_idx.saturating_sub(base_idx);
        let mut bits = vec![0_u16; len];
        if base_idx < presence.len() {
            let copy_len = (presence.len() - base_idx).min(len);
            bits[..copy_len].copy_from_slice(&presence[base_idx..base_idx + copy_len]);
        }
        Self {
            base: base_idx,
            bits,
            updates: Vec::new(),
        }
    }

    #[inline]
    fn get(&self, k: u32) -> u16 {
        (k as usize)
            .checked_sub(self.base)
            .and_then(|off| self.bits.get(off).copied())
            .unwrap_or(0)
    }

    fn set(&mut self, k: u32, stage: usize, found: bool) {
        if stage < 8 {
            if let Some(off) = (k as usize).checked_sub(self.base) {
                if self.bits.len() <= off {
                    self.bits.resize(off + 1, 0);
                }
                let shift = 2 * stage;
                self.bits[off] =
                    (self.bits[off] & !(3 << shift)) | ((1 + u16::from(found)) << shift);
            }
            self.updates.push((k, stage, found));
        }
    }
}

#[derive(Clone, Copy)]
struct PresenceReadView<'a> {
    base: usize,
    bits: &'a [u16],
}

impl PresenceReadView<'_> {
    #[inline]
    fn get(self, k: u32) -> u16 {
        (k as usize)
            .checked_sub(self.base)
            .and_then(|off| self.bits.get(off).copied())
            .unwrap_or(0)
    }
}

enum PresenceStore<'a> {
    Full(&'a mut Vec<u16>),
    Sliced(&'a mut PresenceSlice),
}

impl PresenceStore<'_> {
    #[inline]
    fn get(&self, k: u32) -> u16 {
        match self {
            Self::Full(v) => v.get(k as usize).copied().unwrap_or(0),
            Self::Sliced(s) => s.get(k),
        }
    }

    fn set(&mut self, k: u32, stage: usize, found: bool) {
        if stage < 8 {
            match self {
                Self::Full(v) => {
                    let idx = k as usize;
                    if v.len() <= idx {
                        v.resize(idx + 1, 0);
                    }
                    let shift = 2 * stage;
                    v[idx] = (v[idx] & !(3 << shift)) | ((1 + u16::from(found)) << shift);
                }
                Self::Sliced(s) => s.set(k, stage, found),
            }
        }
    }

    fn read_view(&self) -> PresenceReadView<'_> {
        match self {
            Self::Full(v) => PresenceReadView {
                base: 0,
                bits: v.as_slice(),
            },
            Self::Sliced(s) => PresenceReadView {
                base: s.base,
                bits: s.bits.as_slice(),
            },
        }
    }
}

/// Disjoint-borrow implementation of [`Analyzer::roll_phase`] usable both directly and inside
/// `bands.join` concurrently with next-batch Phase 1.
#[expect(
    clippy::too_many_arguments,
    reason = "disjoint Analyzer fields for overlapped checkpoint rolling"
)]
fn roll_phase_parts(
    ledger: &mut Ledger,
    timeline: &Timeline,
    patterns: &[super::PatternStage],
    photometers: &[Arc<crate::photometry::Photometer>],
    format: FrameFormat,
    bands: &Arc<Bands>,
    pictures: &VecDeque<Arc<Frame>>,
    oldest: u32,
) -> Option<()> {
    if pictures.len() < 256
        || format.width > 1920
        || format.height > 1080
        || format.bit_depth.bits() != 8
    {
        return None;
    }
    if ledger.failed || ledger.retry {
        return None;
    }
    ledger.promote_candidate(oldest, bands);
    let active = ledger
        .active_window_stretch_index()
        .map(|i| &ledger.stretches[i]);
    let from = active.map_or_else(
        || ledger.restart.as_ref().map_or(1, |(n, _)| *n),
        |s| s.from,
    );
    // The roll ends more than 200 frames before the newest frame, and at most 80 frames wait for
    // their bounds unless a caller sets a longer queue. So the last frame that is decided is the
    // nearer end only with such a queue. No clip is known that gets another result without this.
    let trial_cap = active
        .and_then(|s| s.trials.first())
        .map_or(u32::MAX, |(t, _)| t.saturating_sub(1))
        .min(ledger.finalized_frame());
    let pattern_meta: Vec<RollPatternMeta> = patterns
        .iter()
        .map(|stage| RollPatternMeta {
            key: stage.key,
            band: stage.band,
            peer: stage.peer.map(|p| (p.index, p.cutoff)),
        })
        .collect();
    roll_phase_core(
        &mut ledger.phase,
        PresenceStore::Full(&mut ledger.presence),
        from,
        trial_cap,
        timeline,
        &pattern_meta,
        photometers,
        format,
        bands,
        PicWindow::Deque(pictures),
        oldest,
        None,
    )
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "shared checkpoint rolling implementation for both synchronous and async window replay"
)]
fn roll_phase_core(
    phase_slot: &mut Option<Checkpoint>,
    mut presence: PresenceStore<'_>,
    from: u32,
    trial_cap: u32,
    timeline: &Timeline,
    patterns: &[RollPatternMeta],
    photometers: &[Arc<crate::photometry::Photometer>],
    format: FrameFormat,
    bands: &Arc<Bands>,
    pictures: PicWindow<'_>,
    oldest: u32,
    cancel: Option<&AtomicBool>,
) -> Option<()> {
    type WitnessPhotoSlot = (Option<u32>, Vec<u32>, Vec<(u32, u32)>, (u32, u32));
    type GapStageMeta = (
        crate::pattern::DetectorKey,
        crate::pattern::Band,
        Option<(usize, u32)>,
        u32,
    );
    type StrideStageMeta = (
        crate::pattern::DetectorKey,
        crate::pattern::Band,
        Option<(usize, u32)>,
    );
    if pictures.len() < 256
        || format.width > 1920
        || format.height > 1080
        || format.bit_depth.bits() != 8
    {
        return None;
    }
    if phase_slot.as_ref().is_some_and(|p| p.from != from) {
        *phase_slot = None;
    }
    if let Some(p) = phase_slot.as_mut() {
        p.prune_snapshots(oldest);
    }
    let trigger = (oldest + 40).min(trial_cap);
    if from >= trigger {
        return None;
    }
    if phase_slot.as_ref().is_some_and(|p| p.next >= trigger) {
        return Some(());
    }
    let chunk_ahead = if pictures.len() >= 480 { 320 } else { 48 };
    let stop = (oldest + chunk_ahead)
        .min(trial_cap)
        .min(oldest + u32::try_from(pictures.len()).ok()?);
    if stop <= from {
        return None;
    }
    if phase_slot.is_none() {
        let can_init_from_start = from >= oldest;
        let can_init_from_gap = patterns.iter().all(|stage| {
            let win_start = timeline
                .oldest_within(stop - 1, stage.key.time_on_screen)
                .saturating_sub(1)
                .max(from);
            win_start >= oldest
        });
        if !can_init_from_start && !can_init_from_gap {
            return None;
        }
        let stages = patterns
            .iter()
            .map(|stage| (stage.key, stage.band, stage.peer, PhaseState::default()))
            .collect();
        *phase_slot = Some(Checkpoint {
            from,
            next: if can_init_from_start { from } else { 0 },
            stages,
            snapshots: VecDeque::new(),
            scratch: PreScanScratch::default(),
        });
    }
    let phase = phase_slot.as_mut()?;
    let width = usize::try_from(format.width).ok()?;
    let stage_count = phase.stages.len();

    let mut stage_done = [false; 16];
    let needs_gap_init = phase.next == 0;
    // Reusable per-photometry `(cached_frame, lum, block_ranges, (min_l, max_l))` slots:
    // caps memory at ~16 MiB total (vs hundreds of MiB in an unbounded `lum_cache`) and avoids
    // reallocating 8.3 MiB luminance buffers or re-scanning `lum` for `(min_l, max_l)`.
    let mut photo_slots: Vec<WitnessPhotoSlot> = (0..photometers.len())
        .map(|_| (None, Vec::new(), Vec::new(), (u32::MAX, 0)))
        .collect();
    let mut witness_one = |k: u32,
                           wf: &Frame,
                           i: usize,
                           key: &crate::pattern::DetectorKey,
                           band: &crate::pattern::Band,
                           peer: Option<(usize, u32)>,
                           presence: &mut PresenceStore<'_>,
                           scratch: &mut PreScanScratch|
     -> bool {
        if i < 8 {
            let cached = presence.get(k);
            let code = (cached >> (2 * i)) & 3;
            if code == 1 {
                return false;
            }
            if code == 2 {
                return true;
            }
        }
        let slot = &mut photo_slots[key.photometry];
        if slot.0 != Some(k) {
            slot.3 = witness_frame_with_blocks(
                wf,
                &photometers[key.photometry],
                bands,
                &mut slot.1,
                &mut slot.2,
            );
            slot.0 = Some(k);
        }
        let range = slot.3;
        let max_l = range.1;
        let found = if let Some((peer_idx, cutoff)) = peer
            && max_l < cutoff
            && peer_idx < 8
            && {
                let b = presence.get(k);
                ((b >> (2 * peer_idx)) & 3) != 0
            } {
            let b = presence.get(k);
            ((b >> (2 * peer_idx)) & 3) == 2
        } else {
            has_any_pattern_pixel_with_blocks(
                &slot.1,
                width,
                range,
                Some(&slot.2),
                key.critical_difference,
                band,
                key.least_pairs,
                key.checkerboards_exempt,
                bands,
                scratch,
            )
        };
        presence.set(k, i, found);
        found
    };

    if stage_count <= stage_done.len() && (needs_gap_init || stop.saturating_sub(phase.next) >= 16)
    {
        let mut win_starts = [0_u32; 16];
        let mut need_gap = [false; 16];
        let mut gap_empty = [false; 16];
        let mut any_need_gap = false;
        let mut min_win = u32::MAX;
        for (i, (key, _, _, state)) in phase.stages.iter_mut().enumerate() {
            let win_start = timeline
                .oldest_within(stop - 1, key.time_on_screen)
                .saturating_sub(1)
                .max(from);
            win_starts[i] = win_start;
            if win_start < oldest {
                continue;
            }
            let all_known_empty = (win_start..stop).all(|k| {
                let bits = presence.get(k);
                i < 8 && ((bits >> (2 * i)) & 3) == 1
            });
            if all_known_empty {
                state.reset_after_empty_gap();
                stage_done[i] = true;
                continue;
            }
            // Exact backward gap-reset: on long chunks (>= 48 frames) with no known pattern
            // pixel in `win_start..stop`, probe backward from `stop - 1` down to `win_start`
            // (aborting on the very first `found == true` and caching every result in `presence`).
            // On incoherent-texture stretches, this witnesses ~13 frames and skips ~110 frames!
            if (needs_gap_init || stop.saturating_sub(phase.next) >= 48)
                && !(win_start..stop).any(|k| {
                    let bits = presence.get(k);
                    i < 8 && ((bits >> (2 * i)) & 3) == 2
                })
            {
                need_gap[i] = true;
                gap_empty[i] = true;
                any_need_gap = true;
                min_win = min_win.min(win_start);
            }
        }
        if any_need_gap {
            // Check `stop - 1` first (1 frame, zero speculative work when a pattern is already present).
            let mut check_single_k = |k: u32, gap_empty: &mut [bool; 16]| -> Option<()> {
                let Some(wf) = pictures.get(k.checked_sub(oldest)? as usize) else {
                    for i in 0..stage_count {
                        if need_gap[i] && k >= win_starts[i] {
                            gap_empty[i] = false;
                        }
                    }
                    return Some(());
                };
                if wf.timestamp() != timeline.timestamp(k) || *wf.format() != format {
                    for i in 0..stage_count {
                        if need_gap[i] && k >= win_starts[i] {
                            gap_empty[i] = false;
                        }
                    }
                    return Some(());
                }
                for (i, (key, band, peer, _)) in phase.stages.iter().enumerate() {
                    if !need_gap[i] || !gap_empty[i] || k < win_starts[i] {
                        continue;
                    }
                    if witness_one(
                        k,
                        wf,
                        i,
                        key,
                        band,
                        *peer,
                        &mut presence,
                        &mut phase.scratch,
                    ) {
                        gap_empty[i] = false;
                    }
                }
                Some(())
            };
            check_single_k(stop - 1, &mut gap_empty)?;

            // Collect remaining frames in `(min_win..stop - 1).rev()` that still need witnessing.
            let mut rem_frames: Vec<(u32, Arc<Frame>)> = Vec::new();
            for k in (min_win..stop - 1).rev() {
                if !(0..stage_count).any(|i| need_gap[i] && gap_empty[i] && k >= win_starts[i]) {
                    break;
                }
                let Some(wf) = pictures.get(k.checked_sub(oldest)? as usize) else {
                    for i in 0..stage_count {
                        if need_gap[i] && k >= win_starts[i] {
                            gap_empty[i] = false;
                        }
                    }
                    continue;
                };
                if wf.timestamp() != timeline.timestamp(k) || *wf.format() != format {
                    for i in 0..stage_count {
                        if need_gap[i] && k >= win_starts[i] {
                            gap_empty[i] = false;
                        }
                    }
                    continue;
                }
                let any_unknown = (0..stage_count).any(|i| {
                    if !need_gap[i] || !gap_empty[i] || k < win_starts[i] {
                        return false;
                    }
                    let bits = presence.get(k);
                    let code = if i < 8 { (bits >> (2 * i)) & 3 } else { 0 };
                    if code == 2 {
                        gap_empty[i] = false;
                        return false;
                    }
                    code == 0
                });
                if any_unknown {
                    rem_frames.push((k, Arc::clone(wf)));
                }
            }
            if !rem_frames.is_empty()
                && (0..stage_count).any(|i| need_gap[i] && gap_empty[i])
                && !cancel.is_some_and(|c| c.load(Ordering::Relaxed))
            {
                let n_chunks = rem_frames.len().min(6);
                let mut chunks: Vec<Vec<(u32, Arc<Frame>)>> =
                    (0..n_chunks).map(|_| Vec::new()).collect();
                for (idx, item) in rem_frames.into_iter().enumerate() {
                    chunks[idx % n_chunks].push(item);
                }
                let stage_meta: Vec<GapStageMeta> = phase
                    .stages
                    .iter()
                    .enumerate()
                    .map(|(i, (key, band, peer, _))| (*key, *band, *peer, win_starts[i]))
                    .collect();
                let mut init_resolved = 0_u32;
                for i in 0..stage_count {
                    if !need_gap[i] || !gap_empty[i] {
                        init_resolved |= 1_u32 << i;
                    }
                }
                let resolved = std::sync::atomic::AtomicU32::new(init_resolved);
                let presence_ro = presence.read_view();
                let num_photos = photometers.len();
                let chunk_results: Vec<Vec<(u32, usize, bool)>> = bands.run_scratch(
                    chunks,
                    || {
                        let slots: Vec<WitnessPhotoSlot> = (0..num_photos)
                            .map(|_| (None, Vec::new(), Vec::new(), (u32::MAX, 0)))
                            .collect();
                        (slots, Vec::<[u8; 3]>::new(), PreScanScratch::default())
                    },
                    |(slots, codes, scratch), chunk| {
                        let mut out: Vec<(u32, usize, bool)> = Vec::new();
                        for (k, wf) in chunk {
                            let mut local_found: [u8; 16] = [0; 16];
                            let cached_bits = presence_ro.get(k);
                            for (i, slot) in
                                local_found.iter_mut().enumerate().take(stage_count.min(8))
                            {
                                *slot = ((cached_bits >> (2 * i)) & 3) as u8;
                            }
                            for (i, &(key, band, peer, wstart)) in stage_meta.iter().enumerate() {
                                if k < wstart
                                    || (resolved.load(Ordering::Relaxed) & (1_u32 << i)) != 0
                                {
                                    continue;
                                }
                                if local_found[i] != 0 {
                                    if local_found[i] == 2 {
                                        resolved.fetch_or(1_u32 << i, Ordering::Relaxed);
                                    }
                                    continue;
                                }
                                let slot = &mut slots[key.photometry];
                                if slot.0 != Some(k) {
                                    slot.3 = witness_frame_with_blocks_serial(
                                        &wf,
                                        &photometers[key.photometry],
                                        &mut slot.1,
                                        &mut slot.2,
                                        codes,
                                    );
                                    slot.0 = Some(k);
                                }
                                let range = slot.3;
                                let max_l = range.1;
                                let found = if let Some((peer_idx, cutoff)) = peer
                                    && max_l < cutoff
                                    && peer_idx < 16
                                    && local_found[peer_idx] != 0
                                {
                                    local_found[peer_idx] == 2
                                } else {
                                    has_any_pattern_pixel_with_blocks(
                                        &slot.1,
                                        width,
                                        range,
                                        Some(&slot.2),
                                        key.critical_difference,
                                        &band,
                                        key.least_pairs,
                                        key.checkerboards_exempt,
                                        bands,
                                        scratch,
                                    )
                                };
                                local_found[i] = 1 + u8::from(found);
                                out.push((k, i, found));
                                if found {
                                    resolved.fetch_or(1_u32 << i, Ordering::Relaxed);
                                }
                            }
                        }
                        out
                    },
                );
                for chunk_out in chunk_results {
                    for (k, i, found) in chunk_out {
                        presence.set(k, i, found);
                        if found && k >= win_starts[i] {
                            gap_empty[i] = false;
                        }
                    }
                }
            }
            for (i, (_, _, _, state)) in phase.stages.iter_mut().enumerate() {
                if need_gap[i] && gap_empty[i] {
                    state.reset_after_empty_gap();
                    stage_done[i] = true;
                }
            }
        }
    }
    let all_done =
        stage_count <= stage_done.len() && stage_done[..stage_count].iter().all(|&done| done);
    if all_done {
        phase.next = stop;
        phase.record_snapshot();
        return Some(());
    }
    if needs_gap_init {
        *phase_slot = None;
        return None;
    }
    // Pre-witness the deterministic forward stride frames (`!held(gap)` assuming patterns persist)
    // in parallel across `<= 8` chunks so `while phase.next < stop` hits cached `presence` in O(1)
    // without stalling on single-threaded per-frame witnessing.
    if stop.saturating_sub(phase.next) >= 24
        && stage_count <= 16
        && !cancel.is_some_and(|c| c.load(Ordering::Relaxed))
    {
        let mut stride_frames: Vec<(u32, u16, Arc<Frame>)> = Vec::new();
        let mut sim_latest = [0_u32; 16];
        for (i, (_, _, _, state)) in phase.stages.iter().enumerate() {
            sim_latest[i] = state.latest;
        }
        let mut ok_all = true;
        for n in phase.next..stop {
            let mut need_mask = 0_u16;
            let cached_bits = presence.get(n);
            for (i, (key, _, _, state)) in phase.stages.iter().enumerate() {
                if stage_done[i] || state.failed {
                    continue;
                }
                let code = if i < 8 {
                    (cached_bits >> (2 * i)) & 3
                } else {
                    0
                };
                if code == 2 {
                    sim_latest[i] = n;
                    continue;
                }
                let gap = timeline.oldest_within(n, key.time_on_screen);
                let held = sim_latest[i] != 0 && sim_latest[i] + 1 >= gap;
                if !held {
                    if code == 0 {
                        need_mask |= 1_u16 << i;
                    }
                    // Advance stride assuming pattern persists (exact stride on dense pattern stretches).
                    sim_latest[i] = n;
                }
            }
            if need_mask != 0 {
                let Some(wf) = pictures.get(n.checked_sub(oldest)? as usize) else {
                    ok_all = false;
                    break;
                };
                if wf.timestamp() != timeline.timestamp(n) || *wf.format() != format {
                    ok_all = false;
                    break;
                }
                stride_frames.push((n, need_mask, Arc::clone(wf)));
            }
        }
        if ok_all && stride_frames.len() >= 2 {
            let n_chunks = stride_frames.len().min(8);
            let mut chunks: Vec<Vec<(u32, u16, Arc<Frame>)>> =
                (0..n_chunks).map(|_| Vec::new()).collect();
            for (idx, item) in stride_frames.into_iter().enumerate() {
                chunks[idx % n_chunks].push(item);
            }
            let stage_meta: Vec<StrideStageMeta> = phase
                .stages
                .iter()
                .map(|(key, band, peer, _)| (*key, *band, *peer))
                .collect();
            let presence_ro = presence.read_view();
            let num_photos = photometers.len();
            let chunk_results: Vec<Vec<(u32, usize, bool)>> = bands.run_scratch(
                chunks,
                || {
                    let slots: Vec<WitnessPhotoSlot> = (0..num_photos)
                        .map(|_| (None, Vec::new(), Vec::new(), (u32::MAX, 0)))
                        .collect();
                    (slots, Vec::<[u8; 3]>::new(), PreScanScratch::default())
                },
                |(slots, codes, scratch), chunk| {
                    let mut out: Vec<(u32, usize, bool)> = Vec::new();
                    for (k, need_mask, wf) in chunk {
                        let mut local_found: [u8; 16] = [0; 16];
                        let cached_bits = presence_ro.get(k);
                        for (i, slot) in local_found.iter_mut().enumerate().take(stage_count.min(8))
                        {
                            *slot = ((cached_bits >> (2 * i)) & 3) as u8;
                        }
                        for (i, &(key, band, peer)) in stage_meta.iter().enumerate() {
                            if (need_mask & (1_u16 << i)) == 0 || local_found[i] != 0 {
                                continue;
                            }
                            let slot = &mut slots[key.photometry];
                            if slot.0 != Some(k) {
                                slot.3 = witness_frame_with_blocks_serial(
                                    &wf,
                                    &photometers[key.photometry],
                                    &mut slot.1,
                                    &mut slot.2,
                                    codes,
                                );
                                slot.0 = Some(k);
                            }
                            let range = slot.3;
                            let max_l = range.1;
                            let found = if let Some((peer_idx, cutoff)) = peer
                                && max_l < cutoff
                                && peer_idx < 16
                                && local_found[peer_idx] != 0
                            {
                                local_found[peer_idx] == 2
                            } else {
                                has_any_pattern_pixel_with_blocks(
                                    &slot.1,
                                    width,
                                    range,
                                    Some(&slot.2),
                                    key.critical_difference,
                                    &band,
                                    key.least_pairs,
                                    key.checkerboards_exempt,
                                    bands,
                                    scratch,
                                )
                            };
                            local_found[i] = 1 + u8::from(found);
                            out.push((k, i, found));
                        }
                    }
                    out
                },
            );
            for chunk_out in chunk_results {
                for (k, i, found) in chunk_out {
                    presence.set(k, i, found);
                }
            }
        }
    }
    if phase.next >= oldest {
        phase.maybe_record_snapshot();
    }
    while phase.next < stop {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Some(());
        }
        let n = phase.next;
        let frame = pictures.get(n.checked_sub(oldest)? as usize)?;
        if frame.timestamp() != timeline.timestamp(n) || *frame.format() != format {
            *phase_slot = None;
            return None;
        }
        for (i, (key, band, peer, state)) in phase.stages.iter_mut().enumerate() {
            if i < stage_done.len() && stage_done[i] {
                continue;
            }
            let bits = presence.get(n);
            let pres = match if i < 8 { (bits >> (2 * i)) & 3 } else { 0 } {
                1 => Ok(false),
                2 => Ok(true),
                _ => Err(Arc::clone(frame)),
            };
            state.advance_one(n, pres, key.time_on_screen, timeline, |k, wf| {
                witness_one(
                    k,
                    wf,
                    i,
                    key,
                    band,
                    *peer,
                    &mut presence,
                    &mut phase.scratch,
                )
            });
        }
        phase.next += 1;
        phase.maybe_record_snapshot();
    }
    Some(())
}

#[expect(
    clippy::too_many_arguments,
    reason = "shared phase resume helper for both synchronous and async window replay"
)]
fn resume_phase_core(
    rule_sets: &[RuleSet],
    viewing_condition: ViewingCondition,
    format: FrameFormat,
    bands: &Arc<Bands>,
    timeline: &Timeline,
    phase: Option<&Checkpoint>,
    stretch_from: u32,
    stretch_restart: Option<&Arc<Restart>>,
    trial: Option<&(u32, Arc<Restart>)>,
    exact: bool,
    oldest: u32,
) -> Option<Run> {
    let phase = phase?;
    let (trial_from, _) = trial?;
    let (resume_next, selected_stages) = phase.select_for(stretch_from, *trial_from, oldest)?;
    let trial_opt = (!exact).then_some(trial).flatten();
    let mut analyzer = Box::new(fresh_pattern_pass_at(
        rule_sets,
        viewing_condition,
        format,
        timeline,
        stretch_from,
        stretch_restart,
        trial_opt,
        Arc::clone(bands),
    )?);
    for (stage, prior) in analyzer.patterns.iter_mut().zip(selected_stages) {
        if let Some(detector) = stage.detector.as_mut() {
            detector.copy_phase_state(prior)?;
        }
    }
    Some(Run {
        analyzer,
        expected: resume_next,
        kept: Vec::new(),
    })
}

fn resume_phase_parts(
    ledger: &Ledger,
    timeline: &Timeline,
    format: FrameFormat,
    bands: &Arc<Bands>,
    oldest: u32,
) -> Option<Run> {
    let idx = ledger.active_window_stretch_index()?;
    let stretch = &ledger.stretches[idx];
    resume_phase_core(
        &ledger.rule_sets,
        ledger.viewing_condition,
        format,
        bands,
        timeline,
        ledger.phase.as_ref(),
        stretch.from,
        stretch.restart.as_ref(),
        stretch.trials.first(),
        ledger.exact,
        oldest,
    )
}

/// What a detailed pass did with one frame.
enum Read {
    /// The frame only carries the history forward, because the trial starts later.
    HistoryOnly,
    /// The frame a trial started for is due, and the trial does not know enough of its past.
    HistoryMissing,
    /// The pass has read the frame.
    Measured,
}

/// One step of a detailed pass over a stretch, the same between two frames and on the thread that
/// replays a window meanwhile.
struct DetailedStep<'a> {
    timeline: &'a Timeline,
    format: FrameFormat,
    /// The first frame of the stretch.
    from: u32,
    /// The frame a shorter pass starts from, if one is tried.
    trial: Option<u32>,
    /// The first frame of the stretch that still waits.
    requested: Option<u32>,
    /// Whether the frame before and this one wait for their detailed patterns.
    waits: [bool; 2],
    number: u32,
}

impl DetailedStep<'_> {
    /// Takes `frame` into `run`, or returns `None` when it is not the one `run` expects.
    fn read(&self, run: &mut Run, frame: &Frame, presence: &mut PresenceStore<'_>) -> Option<Read> {
        let number = self.number;
        let [needs_area, current] = self.waits;
        let bits = presence.get(number);
        for (i, stage) in run.analyzer.patterns.iter_mut().enumerate() {
            if let Some(detector) = stage.detector.as_mut() {
                detector.history_only = !current;
                detector.known_empty_map = !current && i < 8 && ((bits >> (2 * i)) & 3) == 1;
            }
        }
        if run.expected != number || frame.format() != &self.format {
            return None;
        }
        run.expected += 1;
        let mut measures = number >= self.from;
        if let Some(from) = self.trial
            && number < from
        {
            if measures {
                advance_references(&mut run.analyzer, frame, number, self.timeline, presence);
            }
            if number + 1 < from {
                return Some(Read::HistoryOnly);
            }
            run.analyzer.try_resync_pattern_peers();
            measures = false;
        }
        if measures && !needs_area {
            for stage in &mut run.analyzer.patterns {
                if let Some(detector) = stage.detector.as_mut() {
                    detector.skip_area();
                }
            }
        }
        run.analyzer
            .analyse_patterns(frame, measures.then_some(&mut run.kept))
            .ok()?;
        if self.trial.is_some()
            && let Some(requested) = self.requested
        {
            let deadline = crate::pattern::PatternDetector::history_due(requested, self.timeline);
            if (number + 1 == deadline || number == requested)
                && !run
                    .analyzer
                    .patterns
                    .iter()
                    .filter_map(|stage| stage.detector.as_ref())
                    .all(|detector| detector.history_settled_before(deadline))
            {
                return Some(Read::HistoryMissing);
            }
        }
        Some(Read::Measured)
    }
}

/// Carries the stillness reference of each detector over frame `number`, which a trial skips, and
/// notes in `presence` whether the frame has a pattern.
fn advance_references(
    analyzer: &mut Analyzer,
    frame: &Frame,
    number: u32,
    timeline: &Timeline,
    presence: &mut PresenceStore<'_>,
) {
    let mut saved = None;
    let bits = presence.get(number);
    for (i, stage) in analyzer.patterns.iter_mut().enumerate() {
        if let Some(detector) = &mut stage.detector {
            let photo = &analyzer.photometries[stage.key.photometry];
            detector.advance_reference_noting(
                number,
                match if i < 8 { (bits >> (2 * i)) & 3 } else { 0 } {
                    1 => Ok(false),
                    2 => Ok(true),
                    _ => Err(Arc::clone(
                        saved.get_or_insert_with(|| Arc::new(frame.clone())),
                    )),
                },
                timeline,
                &analyzer.bands,
                &mut analyzer.pattern_staging,
                &photo.photometer,
                &mut |k, found| presence.set(k, i, found),
            );
        }
    }
}

/// Disjoint-borrow implementation of [`Analyzer::replay_into`].
#[expect(
    clippy::too_many_lines,
    reason = "each replay step validates the next frame and commits its patterns together"
)]
fn replay_into_parts(
    ledger: &mut Ledger,
    timeline: &Timeline,
    patterns: &[super::PatternStage],
    format: FrameFormat,
    bands: &Arc<Bands>,
    number: u32,
    frame: &Frame,
) -> Option<()> {
    let frames = timeline.frames();
    if number == 0 || number > frames || frame.timestamp() != timeline.timestamp(number) {
        return None;
    }
    let stretch = ledger.stretches.get(ledger.next)?;
    let (first, last) = stretch.read?;
    if !(first..=last).contains(&number) {
        return None;
    }
    let trial_opt = (!ledger.exact).then(|| stretch.trials.first()).flatten();
    if ledger.run.is_none() {
        if number != first {
            return None;
        }
        let mut analyzer = fresh_pattern_pass_for(
            &ledger.rule_sets,
            ledger.viewing_condition,
            format,
            timeline,
            stretch,
            trial_opt,
            Arc::clone(bands),
        )?;
        if !ledger.exact
            && let Some((trial_from, _)) = stretch.trials.first()
            && first > stretch.from
            && let Some(TrialPrefix::Exact { safe_froms, .. }) = trial_prefix_start(
                timeline,
                patterns,
                &ledger.presence,
                None,
                stretch.from,
                *trial_from,
            )
        {
            for (i, stage) in analyzer.patterns.iter_mut().enumerate() {
                if let Some(d) = &mut stage.detector {
                    let sfrom = safe_froms.get(i).copied().unwrap_or(stretch.from);
                    let photo = &analyzer.photometries[stage.key.photometry];
                    for n in sfrom..first {
                        let bits = ledger.presence.get(n as usize).copied().unwrap_or(0);
                        let code = if i < 8 { (bits >> (2 * i)) & 3 } else { 0 };
                        let mapped = code == 2;
                        d.advance_reference(
                            n,
                            Ok(mapped),
                            timeline,
                            &analyzer.bands,
                            &mut analyzer.pattern_staging,
                            &photo.photometer,
                        );
                    }
                }
            }
        }
        ledger.run = Some(Run {
            analyzer: Box::new(analyzer),
            kept: Vec::new(),
            expected: first,
        });
    }
    let waits = [number - 1, number].map(|number| ledger.waits_for(number));
    let trial = trial_opt.map(|(from, _)| *from);
    let requested = trial.and_then(|_| ledger.first_waiting(stretch.from, last));
    let run = ledger.run.as_mut()?;
    let step = DetailedStep {
        timeline,
        format,
        from: stretch.from,
        trial,
        requested,
        waits,
        number,
    };
    match step.read(run, frame, &mut PresenceStore::Full(&mut ledger.presence))? {
        Read::HistoryOnly => return Some(()),
        Read::HistoryMissing => {
            ledger.retry = true;
            ledger.run = None;
            return Some(());
        }
        Read::Measured => {}
    }
    if number == last && number == frames {
        run.analyzer
            .end_patterns(ledger.stated, &mut run.kept)
            .ok()?;
        ledger.measured_end = Some(run.analyzer.timeline.as_ref()?.end_of_newest());
    }
    for replayed in std::mem::take(&mut run.kept) {
        if let Some(measured) = replayed.number()
            && ledger.waits_for(measured)
        {
            ledger.replayed.insert(measured, replayed);
        }
    }
    if number == last {
        ledger.run = None;
        ledger.next += 1;
    }
    Some(())
}

/// The frames a replay worker measures in one batch. With [`batches_at_once`] this bounds the memory
/// of the replay. Why 2:
/// `docs/adr/0710-the-replay-measures-two-frames-at-a-time.md`.
const REPLAY_BATCH_FRAMES: usize = 2;

/// The batches that each of `active` replay workers may hold on a pool of `threads` threads: the one its
/// detectors take over, and those that are measured ahead of it. Three workers hold two each. The
/// workers that are left share out the batches of those that have ended, as far as their threads can
/// measure them, so the replay never holds more than with three workers. Why two for three workers:
/// `docs/adr/0713-a-replay-worker-reads-on-while-it-measures.md`.
fn batches_at_once(active: usize, threads: usize, models: usize) -> usize {
    const ALL_WORKERS: usize = 6;
    let measured_at_once = threads / (REPLAY_BATCH_FRAMES * models.max(1));
    (ALL_WORKERS / active.max(1))
        .min(measured_at_once + 1)
        .max(2)
}

/// Runs one frame-parallel replay batch of up to `batch_replay_chunk_size()` frames from
/// `pictures` starting at `start_n` (inclusive) through at most `max_end_n` (inclusive).
/// Returns `Some(0)` when not batch-eligible (caller should run single-frame `replay_into_parts`),
/// `Some(consumed)` when `consumed >= 1` frames were processed, or `None` on fatal replay error.
#[expect(
    clippy::too_many_lines,
    reason = "shared frame-parallel batch replay helper for synchronous window replay"
)]
fn replay_batch_into_parts(
    ledger: &mut Ledger,
    timeline: &Timeline,
    format: FrameFormat,
    pictures: &VecDeque<Arc<Frame>>,
    oldest: u32,
    start_n: u32,
    max_end_n: u32,
) -> Option<u32> {
    if ledger.failed || ledger.retry || start_n >= max_end_n {
        return Some(0);
    }
    let frames = timeline.frames();
    let stretch = ledger.stretches.get(ledger.next)?;
    let (first, read_last) = stretch.read?;
    let from = stretch.from;
    let min_measure = if !ledger.exact
        && let Some((tfrom, _)) = stretch.trials.first()
    {
        stretch.from.max(*tfrom)
    } else {
        stretch.from
    };
    if start_n < min_measure {
        return Some(0);
    }
    let chunk_cap = {
        let Some(run) = ledger.run.as_ref() else {
            return Some(0);
        };
        if run.expected != start_n || !run.analyzer.can_batch_pattern_replay() {
            return Some(0);
        }
        run.analyzer.batch_replay_chunk_size()
    };
    let batch_len = usize::try_from(max_end_n - start_n + 1)
        .ok()?
        .min(chunk_cap);
    if batch_len < 2 {
        return Some(0);
    }
    let batch_len_u32 = u32::try_from(batch_len).ok()?;
    let mut items = Vec::with_capacity(batch_len);
    for offset_k in 0..batch_len_u32 {
        let k = start_n + offset_k;
        if k == 0 || k > frames || !(first..=read_last).contains(&k) {
            return Some(0);
        }
        let pic = pictures.get((k.checked_sub(oldest)?) as usize)?;
        if pic.timestamp() != timeline.timestamp(k) || pic.format() != &format {
            return Some(0);
        }
        let current = ledger.waits_for(k);
        let needs_area = ledger.waits_for(k - 1);
        let presence_bits = ledger.presence.get(k as usize).copied().unwrap_or(0);
        items.push(BatchReplayInput {
            frame: pic,
            current,
            needs_area,
            presence_bits,
        });
    }
    let mut run = ledger.run.take()?;
    let batch_res =
        run.analyzer
            .analyse_patterns_batch(&items, &mut run.kept, |analyzer, kept, idx| {
                let k = start_n + u32::try_from(idx).expect("small batch");
                if !ledger.exact
                    && !ledger.stretches[ledger.next].trials.is_empty()
                    && let Some(requested) = ledger.first_waiting(from, read_last)
                    && let deadline =
                        crate::pattern::PatternDetector::history_due(requested, timeline)
                    && (k + 1 == deadline || k == requested)
                {
                    let valid = analyzer
                        .patterns
                        .iter()
                        .filter_map(|s| s.detector.as_ref())
                        .all(|d| d.history_settled_before(deadline));
                    if !valid {
                        ledger.retry = true;
                        return Ok(BatchFrameAction::Stop);
                    }
                }
                if k == read_last && k == frames {
                    analyzer.end_patterns(ledger.stated, kept)?;
                    ledger.measured_end = analyzer.timeline.as_ref().map(Timeline::end_of_newest);
                }
                for replayed in std::mem::take(kept) {
                    if let Some(measured) = replayed.number()
                        && ledger.waits_for(measured)
                    {
                        ledger.replayed.insert(measured, replayed);
                    }
                }
                Ok(BatchFrameAction::Continue)
            });
    let Ok(consumed) = batch_res else {
        return None;
    };
    let consumed_u32 = u32::try_from(consumed).ok()?;
    run.expected += consumed_u32;
    if ledger.retry {
        return Some(consumed_u32);
    }
    if consumed_u32 > 0 && start_n + consumed_u32 - 1 == read_last {
        ledger.next += 1;
    } else {
        ledger.run = Some(run);
    }
    Some(consumed_u32)
}

/// Disjoint-borrow implementation of [`Analyzer::use_window`] for overlapping `roll_phase`
/// and in-memory pattern replay inside `bands.join` concurrently with next-batch Phase 1.
/// Returns `Some((oldest, frames))` if any frames were replayed and need draining into rules.
#[expect(
    clippy::too_many_arguments,
    reason = "disjoint Analyzer fields for overlapped window replay inside bands.join"
)]
pub(super) fn use_window_parts(
    ledger: &mut Ledger,
    timeline: &Timeline,
    patterns: &[super::PatternStage],
    photometers: &[Arc<crate::photometry::Photometer>],
    format: FrameFormat,
    bands: &Arc<Bands>,
    frames_committed: u64,
    pictures: &VecDeque<Arc<Frame>>,
    near_eviction: bool,
) -> Option<(u32, u32)> {
    let exact = ledger.exact;
    ledger.exact = false;
    let res = read_window_parts(
        ledger,
        timeline,
        patterns,
        photometers,
        format,
        bands,
        frames_committed,
        pictures,
        near_eviction,
    );
    ledger.exact = exact;
    res
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "disjoint Analyzer fields for overlapped window replay with batch acceleration"
)]
fn read_window_parts(
    ledger: &mut Ledger,
    timeline: &Timeline,
    patterns: &[super::PatternStage],
    photometers: &[Arc<crate::photometry::Photometer>],
    format: FrameFormat,
    bands: &Arc<Bands>,
    frames_committed: u64,
    pictures: &VecDeque<Arc<Frame>>,
    near_eviction: bool,
) -> Option<(u32, u32)> {
    let timeline_frames = timeline.frames();
    let committed = u32::try_from(frames_committed).ok()?;
    let frames = committed.min(timeline_frames);
    let buffered = u32::try_from(pictures.len()).ok()?;
    let earlier = frames.checked_sub(buffered)?;
    let oldest = earlier + 1;
    if near_eviction {
        roll_phase_parts(
            ledger,
            timeline,
            patterns,
            photometers,
            format,
            bands,
            pictures,
            oldest,
        );
    }
    let mut replayed_any = false;
    loop {
        if ledger.failed {
            break;
        }
        let Some(idx) = ledger.active_window_stretch_index() else {
            break;
        };
        ledger.next = idx;
        let stretch = &ledger.stretches[idx];
        let first = stretch.from.saturating_sub(1).max(1);
        let raw_last = (stretch.last_inconclusive + 1).min(timeline_frames);
        let last = raw_last.min(frames);
        let closed = raw_last <= frames
            && (idx + 1 < ledger.stretches.len()
                || ledger
                    .restart
                    .as_ref()
                    .is_some_and(|(at, _)| *at > stretch.last_inconclusive + 2));
        if closed && !ledger.stretch_has_pending(stretch) {
            ledger.stretches.remove(idx);
            ledger.run = None;
            ledger.next = 0;
            continue;
        }
        let start = ledger.run.as_ref().map_or(first, |run| run.expected);
        if start > last {
            break;
        }
        if start < oldest {
            if ledger.run.is_some() {
                ledger.run = None;
                ledger.stretches[idx].window_skipped = true;
                continue;
            }
            let Some(resumed) = resume_phase_parts(ledger, timeline, format, bands, oldest) else {
                ledger.stretches[idx].window_skipped = true;
                continue;
            };
            ledger.run = Some(resumed);
            continue;
        }
        if !closed && start > oldest + 64 {
            break;
        }
        let last = if closed {
            last
        } else {
            let last = ledger.last_to_read(stretch, frames);
            if last + 40 >= frames {
                last.min(stretch.last_inconclusive)
            } else {
                last
            }
        };
        let mut replayed_count = 0_usize;
        let budget: usize = if start <= oldest + 48 { usize::MAX } else { 4 };
        let mut budget_hit = false;
        ledger.stretches[idx].read = Some((first, if closed { last } else { u32::MAX }));
        let mut n = start;
        while n <= last {
            let rem_budget = budget.saturating_sub(replayed_count);
            let max_end_n = if rem_budget == usize::MAX {
                last
            } else {
                let cap = u32::try_from(rem_budget.max(1)).unwrap_or(u32::MAX);
                n.saturating_add(cap.saturating_sub(1)).min(last)
            };
            match replay_batch_into_parts(ledger, timeline, format, pictures, oldest, n, max_end_n)
            {
                None => {
                    ledger.failed = true;
                    ledger.run = None;
                    replayed_any = true;
                    break;
                }
                Some(consumed) if consumed > 0 => {
                    replayed_any = true;
                    ledger.read_from_memory += u64::from(consumed);
                    replayed_count += consumed as usize;
                    n += consumed;
                    if ledger.failed || ledger.retry {
                        break;
                    }
                    if n <= last && replayed_count >= budget {
                        budget_hit = true;
                        break;
                    }
                }
                Some(_) => {
                    let offset = (n - oldest) as usize;
                    if !ledger.failed
                        && !ledger.retry
                        && replay_into_parts(
                            ledger,
                            timeline,
                            patterns,
                            format,
                            bands,
                            n,
                            &pictures[offset],
                        )
                        .is_none()
                    {
                        ledger.failed = true;
                        ledger.run = None;
                    }
                    replayed_any = true;
                    ledger.read_from_memory += 1;
                    replayed_count += 1;
                    n += 1;
                    if ledger.failed || ledger.retry {
                        break;
                    }
                    if n <= last && replayed_count >= budget {
                        budget_hit = true;
                        break;
                    }
                }
            }
        }
        if ledger.retry {
            ledger.retry = false;
            if !ledger.stretches[idx].trials.is_empty() {
                ledger.stretches[idx].trials.remove(0);
            }
            continue;
        }
        if ledger.failed || budget_hit {
            break;
        }
        if !closed && (last > oldest + 64 || ledger.has_unsettled_backlog()) {
            break;
        }
        ledger.stretches.remove(idx);
        ledger.run = None;
        ledger.next = 0;
    }
    replayed_any.then_some((oldest, frames))
}

struct StretchSnap {
    from: u32,
    restart: Option<Arc<Restart>>,
    trials: Vec<(u32, Arc<Restart>)>,
    read: Option<(u32, u32)>,
    was_closed: bool,
    snap_last: u32,
    waits_for: Vec<u32>,
    unreplayed: BTreeSet<u32>,
}

impl StretchSnap {
    #[inline]
    fn waits_for(&self, number: u32) -> bool {
        self.waits_for.binary_search(&number).is_ok()
    }
}

struct WindowJob {
    rule_sets: Vec<RuleSet>,
    viewing_condition: ViewingCondition,
    format: FrameFormat,
    bands: Arc<Bands>,
    timeline: Timeline,
    patterns: Vec<RollPatternMeta>,
    photometers: Vec<Arc<crate::photometry::Photometer>>,
    pictures: Vec<Arc<Frame>>,
    snap_oldest: u32,
    near_eviction: bool,
    roll_from: u32,
    roll_trial_cap: u32,
    phase: Option<Checkpoint>,
    run: Option<Run>,
    presence: PresenceSlice,
    stretch0: Option<StretchSnap>,
}

struct StretchOut {
    from: u32,
    was_closed: bool,
    finished: bool,
    window_skipped: bool,
    trials_popped: usize,
    read: Option<(u32, u32)>,
}

struct WindowOut {
    phase: Option<Checkpoint>,
    run: Option<Run>,
    pictures: Vec<Arc<Frame>>,
    snap_oldest: u32,
    presence_updates: Vec<(u32, usize, bool)>,
    replayed: Vec<(u32, Replayed)>,
    /// How many frames the job read for [`Ledger::read_from_memory`].
    read_from_memory: u64,
    failed: bool,
    stretch: Option<StretchOut>,
}

#[derive(Clone, Copy, Debug)]
struct InFlightMeta {
    eviction_guard_oldest: u32,
}

/// Dedicated background worker for in-memory pattern window checkpoint rolling and replay.
///
/// Runs completely off `bands.join` so All-6 Phase 1 + Phase 1b saturate all worker cores
/// across consecutive batches while `roll_phase` and `read_window` progress concurrently.
pub(super) struct AsyncWindowReplay {
    tx: Option<mpsc::Sender<Box<WindowJob>>>,
    rx: mpsc::Receiver<WindowOut>,
    handle: Option<thread::JoinHandle<()>>,
    cancel: Arc<AtomicBool>,
    in_flight: Option<InFlightMeta>,
}

impl core::fmt::Debug for AsyncWindowReplay {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("AsyncWindowReplay")
            .field("in_flight", &self.in_flight)
            .finish_non_exhaustive()
    }
}

impl AsyncWindowReplay {
    fn spawn() -> Option<Self> {
        let (job_tx, job_rx) = mpsc::channel::<Box<WindowJob>>();
        let (out_tx, out_rx) = mpsc::channel::<WindowOut>();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let handle = thread::Builder::new()
            .name("window-replay".into())
            .spawn(move || {
                for job in job_rx {
                    let out = run_window_job(*job, &worker_cancel);
                    if out_tx.send(out).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            tx: Some(job_tx),
            rx: out_rx,
            handle: Some(handle),
            cancel,
            in_flight: None,
        })
    }

    fn is_in_flight(&self) -> bool {
        self.in_flight.is_some()
    }

    fn eviction_guard_oldest(&self) -> Option<u32> {
        self.in_flight.map(|m| m.eviction_guard_oldest)
    }

    fn submit(&mut self, job: Box<WindowJob>, meta: InFlightMeta) -> Result<(), Box<WindowJob>> {
        let Some(tx) = self.tx.as_ref() else {
            return Err(job);
        };
        match tx.send(job) {
            Ok(()) => {
                self.in_flight = Some(meta);
                Ok(())
            }
            Err(mpsc::SendError(job)) => Err(job),
        }
    }

    fn try_recv(&mut self) -> Option<WindowOut> {
        self.in_flight?;
        match self.rx.try_recv() {
            Ok(out) => {
                self.in_flight = None;
                Some(out)
            }
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.in_flight = None;
                None
            }
        }
    }

    fn recv_blocking(&mut self) -> Option<WindowOut> {
        self.in_flight?;
        if let Ok(out) = self.rx.try_recv() {
            self.in_flight = None;
            return Some(out);
        }
        let out = self.rx.recv().ok();
        self.in_flight = None;
        out
    }
}

impl Drop for AsyncWindowReplay {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        drop(self.tx.take());
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "single-frame replay step inside async window worker"
)]
fn replay_into_async(
    rule_sets: &[RuleSet],
    viewing_condition: ViewingCondition,
    format: FrameFormat,
    bands: &Arc<Bands>,
    timeline: &Timeline,
    run_slot: &mut Option<Run>,
    presence: &mut PresenceSlice,
    stretch: &StretchSnap,
    active_trial: Option<&(u32, Arc<Restart>)>,
    read_range: (u32, u32),
    number: u32,
    frame: &Frame,
    retry: &mut bool,
    replayed_out: &mut Vec<(u32, Replayed)>,
    unreplayed: &mut BTreeSet<u32>,
) -> Option<()> {
    let frames = timeline.frames();
    if number == 0 || number > frames || frame.timestamp() != timeline.timestamp(number) {
        return None;
    }
    let (first, last) = read_range;
    if !(first..=last).contains(&number) {
        return None;
    }
    if run_slot.is_none() {
        if number != first {
            return None;
        }
        let analyzer = fresh_pattern_pass_at(
            rule_sets,
            viewing_condition,
            format,
            timeline,
            stretch.from,
            stretch.restart.as_ref(),
            active_trial,
            Arc::clone(bands),
        )?;
        *run_slot = Some(Run {
            analyzer: Box::new(analyzer),
            kept: Vec::new(),
            expected: first,
        });
    }
    let run = run_slot.as_mut()?;
    let step = DetailedStep {
        timeline,
        format,
        from: stretch.from,
        trial: active_trial.map(|(from, _)| *from),
        requested: unreplayed
            .first()
            .copied()
            .filter(|&waiting| waiting <= last),
        waits: [number - 1, number].map(|number| stretch.waits_for(number)),
        number,
    };
    match step.read(run, frame, &mut PresenceStore::Sliced(presence))? {
        Read::HistoryOnly => return Some(()),
        Read::HistoryMissing => {
            *retry = true;
            *run_slot = None;
            return Some(());
        }
        Read::Measured => {}
    }
    for replayed in std::mem::take(&mut run.kept) {
        if let Some(measured) = replayed.number()
            && stretch.waits_for(measured)
        {
            unreplayed.remove(&measured);
            replayed_out.push((measured, replayed));
        }
    }
    if number == last {
        *run_slot = None;
    }
    Some(())
}

#[expect(
    clippy::too_many_lines,
    reason = "executes roll_phase and read_window asynchronously on one snapshot"
)]
fn run_window_job(mut job: WindowJob, cancel: &AtomicBool) -> WindowOut {
    let oldest = job.snap_oldest;
    if job.near_eviction && !cancel.load(Ordering::Relaxed) {
        roll_phase_core(
            &mut job.phase,
            PresenceStore::Sliced(&mut job.presence),
            job.roll_from,
            job.roll_trial_cap,
            &job.timeline,
            &job.patterns,
            &job.photometers,
            job.format,
            &job.bands,
            PicWindow::Slice(&job.pictures),
            oldest,
            Some(cancel),
        );
    }

    let mut replayed_out: Vec<(u32, Replayed)> = Vec::new();
    let mut read_from_memory = 0;
    let mut failed = false;
    let mut stretch_out = None;

    if let Some(stretch) = job.stretch0.take() {
        let stretch_from = stretch.from;
        let stretch_was_closed = stretch.was_closed;
        let mut stretch_finished = false;
        let mut stretch_window_skipped = false;
        let mut stretch_read = stretch.read;
        let first = stretch.from.saturating_sub(1).max(1);
        let last = stretch.snap_last;
        let closed = stretch.was_closed;
        let mut trials_idx = 0_usize;
        let mut unreplayed = stretch.unreplayed.clone();
        loop {
            if failed || cancel.load(Ordering::Relaxed) {
                break;
            }
            let start = job.run.as_ref().map_or(first, |run| run.expected);
            if start > last {
                if closed && unreplayed.is_empty() {
                    stretch_finished = true;
                    job.run = None;
                }
                break;
            }
            if start < oldest {
                if job.run.is_some() {
                    job.run = None;
                    stretch_window_skipped = true;
                    break;
                }
                let active_trial = stretch.trials.get(trials_idx);
                let Some(resumed) = resume_phase_core(
                    &job.rule_sets,
                    job.viewing_condition,
                    job.format,
                    &job.bands,
                    &job.timeline,
                    job.phase.as_ref(),
                    stretch.from,
                    stretch.restart.as_ref(),
                    active_trial,
                    false,
                    oldest,
                ) else {
                    stretch_window_skipped = true;
                    break;
                };
                job.run = Some(resumed);
                continue;
            }
            let read_range = (first, if closed { last } else { u32::MAX });
            stretch_read = Some(read_range);
            let mut retry = false;
            let timeline_frames = job.timeline.frames();
            let mut n = start;
            while n <= last {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let active_trial = stretch.trials.get(trials_idx);
                let min_measure =
                    active_trial.map_or(stretch.from, |(tf, _)| stretch.from.max(*tf));
                let batch_len = if n >= min_measure
                    && let Some(run) = job.run.as_ref()
                    && run.expected == n
                    && run.analyzer.can_batch_pattern_replay()
                {
                    let cap = run.analyzer.batch_replay_chunk_size();
                    let len = usize::try_from(last - n + 1).unwrap_or(cap).min(cap);
                    let valid_batch = len >= 2
                        && (0..u32::try_from(len).unwrap_or(0)).all(|off| {
                            let k = n + off;
                            k >= 1
                                && k <= timeline_frames
                                && (read_range.0..=read_range.1).contains(&k)
                                && job.pictures.get((k - oldest) as usize).is_some_and(|pic| {
                                    pic.timestamp() == job.timeline.timestamp(k)
                                        && pic.format() == &job.format
                                })
                        });
                    if valid_batch { len } else { 0 }
                } else {
                    0
                };
                if batch_len >= 2 {
                    let batch_len_u32 = u32::try_from(batch_len).expect("small batch");
                    let mut items = Vec::with_capacity(batch_len);
                    for off in 0..batch_len_u32 {
                        let k = n + off;
                        items.push(BatchReplayInput {
                            frame: &job.pictures[(k - oldest) as usize],
                            current: stretch.waits_for(k),
                            needs_area: stretch.waits_for(k - 1),
                            presence_bits: job.presence.get(k),
                        });
                    }
                    let run = job.run.as_mut().expect("checked Some above");
                    let batch_res = run.analyzer.analyse_patterns_batch(
                        &items,
                        &mut run.kept,
                        |analyzer, kept, idx| {
                            let k = n + u32::try_from(idx).expect("small batch");
                            if active_trial.is_some()
                                && let Some(&requested) = unreplayed.first()
                                && requested <= read_range.1
                            {
                                let deadline = crate::pattern::PatternDetector::history_due(
                                    requested,
                                    &job.timeline,
                                );
                                if k + 1 == deadline || k == requested {
                                    let valid = analyzer
                                        .patterns
                                        .iter()
                                        .filter_map(|s| s.detector.as_ref())
                                        .all(|d| d.history_settled_before(deadline));
                                    if !valid {
                                        retry = true;
                                        return Ok(BatchFrameAction::Stop);
                                    }
                                }
                            }
                            for replayed in std::mem::take(kept) {
                                if let Some(measured) = replayed.number()
                                    && stretch.waits_for(measured)
                                {
                                    unreplayed.remove(&measured);
                                    replayed_out.push((measured, replayed));
                                }
                            }
                            if cancel.load(Ordering::Relaxed) {
                                return Ok(BatchFrameAction::Stop);
                            }
                            Ok(BatchFrameAction::Continue)
                        },
                    );
                    if let Ok(consumed) = batch_res {
                        let consumed_u32 = u32::try_from(consumed).unwrap_or(0);
                        run.expected += consumed_u32;
                        read_from_memory += u64::from(consumed_u32);
                        n += consumed_u32;
                        if retry {
                            job.run = None;
                            break;
                        }
                        if consumed_u32 > 0 && n - 1 == read_range.1 {
                            job.run = None;
                        }
                    } else {
                        failed = true;
                        job.run = None;
                        break;
                    }
                    continue;
                }
                let offset = (n - oldest) as usize;
                if replay_into_async(
                    &job.rule_sets,
                    job.viewing_condition,
                    job.format,
                    &job.bands,
                    &job.timeline,
                    &mut job.run,
                    &mut job.presence,
                    &stretch,
                    active_trial,
                    read_range,
                    n,
                    &job.pictures[offset],
                    &mut retry,
                    &mut replayed_out,
                    &mut unreplayed,
                )
                .is_none()
                {
                    failed = true;
                    job.run = None;
                }
                read_from_memory += 1;
                n += 1;
                if failed || retry {
                    break;
                }
            }
            if retry {
                replayed_out.clear();
                unreplayed.clone_from(&stretch.unreplayed);
                if trials_idx < stretch.trials.len() {
                    trials_idx += 1;
                }
                continue;
            }
            if failed || cancel.load(Ordering::Relaxed) {
                break;
            }
            if closed {
                stretch_finished = true;
                job.run = None;
            }
            break;
        }
        stretch_out = Some(StretchOut {
            from: stretch_from,
            was_closed: stretch_was_closed,
            finished: stretch_finished,
            window_skipped: stretch_window_skipped,
            trials_popped: trials_idx,
            read: stretch_read,
        });
    }

    if let Some(run) = job.run.as_mut() {
        run.analyzer.trim_replay_spares(2);
        run.analyzer.pattern_staging.trim_cold();
        run.analyzer.map_pool.trim(2);
    }
    if let Some(phase) = job.phase.as_mut() {
        phase.scratch.trim_cold();
    }

    WindowOut {
        phase: job.phase,
        run: job.run,
        pictures: job.pictures,
        snap_oldest: job.snap_oldest,
        presence_updates: job.presence.updates,
        replayed: replayed_out,
        read_from_memory,
        failed,
        stretch: stretch_out,
    }
}

impl Analyzer {
    /// Whether in-memory window replay should run asynchronously off `bands.join`.
    /// Gated on `>= 4` pool threads so a blocking barrier on the `offer_stream` thread
    /// always leaves `>= 3` pool threads available for the worker's `bands` calls.
    pub(super) fn use_async_window(&self) -> bool {
        self.bands.thread_count() >= 4
    }

    pub(super) fn has_async_window_in_flight(&self) -> bool {
        self.async_window
            .as_ref()
            .is_some_and(AsyncWindowReplay::is_in_flight)
    }

    /// Drains any pending pattern replay frame captures produced during async window merges.
    pub(super) fn take_replay_captures(&mut self) -> Vec<(u64, Arc<Frame>)> {
        core::mem::take(&mut self.pending_replay_captures)
    }

    fn merge_async_window_out(&mut self, out: WindowOut) {
        let WindowOut {
            phase,
            run,
            pictures,
            snap_oldest,
            presence_updates,
            replayed,
            read_from_memory,
            failed,
            stretch,
        } = out;
        if let Some(ledger) = self.ledger.as_deref_mut() {
            ledger.read_from_memory += read_from_memory;
            ledger.phase = phase;
            ledger.run = run;
            ledger.failed |= failed;
            for (k, stage_idx, found) in presence_updates {
                if stage_idx < 8 {
                    let idx = k as usize;
                    if ledger.presence.len() <= idx {
                        ledger.presence.resize(idx + 1, 0);
                    }
                    let shift = 2 * stage_idx;
                    if (ledger.presence[idx] & (3 << shift)) == 0 {
                        ledger.presence[idx] |= (1 + u16::from(found)) << shift;
                    }
                }
            }
            for (measured, item) in replayed {
                if ledger.waits_for(measured) {
                    ledger.replayed.insert(measured, item);
                }
            }
            if let Some(stretch_out) = stretch
                && let Some(idx) = ledger
                    .stretches
                    .iter()
                    .position(|s| s.from == stretch_out.from)
            {
                let pop = stretch_out
                    .trials_popped
                    .min(ledger.stretches[idx].trials.len());
                if pop > 0 {
                    ledger.stretches[idx].trials.drain(..pop);
                }
                if let Some(read) = stretch_out.read {
                    ledger.stretches[idx].read = Some(read);
                }
                if stretch_out.window_skipped {
                    ledger.stretches[idx].window_skipped = true;
                    ledger.run = None;
                }
                if stretch_out.finished
                    && stretch_out.was_closed
                    && !ledger.stretch_has_pending(&ledger.stretches[idx])
                {
                    ledger.stretches.remove(idx);
                    ledger.run = None;
                    ledger.next = 0;
                }
            }
        }
        let captured = self.stills_of_window(|number| {
            let index = usize::try_from(number.checked_sub(snap_oldest)?).ok()?;
            pictures.get(index)
        });
        self.pending_replay_captures.extend(captured);
        self.drain_ledger();
        if let (Some(ledger), Some(timeline)) = (self.ledger.as_deref_mut(), self.timeline.as_ref())
            && let Ok(committed) = u32::try_from(self.frames)
        {
            let timeline_frames = timeline.frames();
            let frames = committed.min(timeline_frames);
            ledger.prune_closed_settled(timeline_frames, frames);
        }
        if let (Some(pool), Some(ledger)) = (&self.async_pattern, &self.ledger) {
            pool.detailed(ledger.detailed_run());
        }
    }

    /// Synchronously joins any in-flight async window replay job and merges its output.
    pub(super) fn join_async_window(&mut self) {
        let out = self
            .async_window
            .as_mut()
            .and_then(AsyncWindowReplay::recv_blocking);
        if let Some(out) = out {
            self.merge_async_window_out(out);
        }
    }

    /// Non-blockingly polls any completed async window job, enforces eviction backpressure when
    /// needed, and dispatches the next background `roll_phase` / `read_window` job if work exists.
    #[expect(
        clippy::too_many_lines,
        reason = "poll, eviction guard, and snapshot dispatch share window range computations"
    )]
    pub(super) fn step_async_window(&mut self, window: Option<&super::parallel::ReplayWindow>) {
        if !self.use_async_window()
            || self.ledger.is_none()
            || !self.pattern_bounds_resolved()
            || frame_pixels(self.frame) > 500_000
        {
            return;
        }
        let active_window = window.filter(|w| w.budget > 0 && !w.pictures.is_empty());

        // 1. Non-blocking poll for any completed background window job.
        if let Some(out) = self
            .async_window
            .as_mut()
            .and_then(AsyncWindowReplay::try_recv)
        {
            self.merge_async_window_out(out);
        }

        let Some(w) = active_window else {
            return;
        };
        let Some(timeline_frames) = self.timeline.as_ref().map(Timeline::frames) else {
            return;
        };
        let Ok(committed) = u32::try_from(self.frames) else {
            return;
        };
        let frames = committed.min(timeline_frames);
        let Ok(buffered) = u32::try_from(w.pictures.len()) else {
            return;
        };
        let Some(earlier) = frames.checked_sub(buffered) else {
            return;
        };
        let oldest = earlier + 1;
        let near_eviction = w.near_eviction();

        // 2. Eviction backpressure guard: only wait if eviction is about to pass the in-flight
        // job's safe resume point or pin too many evicted frames.
        if let Some(guard_oldest) = self
            .async_window
            .as_ref()
            .and_then(AsyncWindowReplay::eviction_guard_oldest)
        {
            if near_eviction && oldest >= guard_oldest {
                self.join_async_window();
            } else {
                return;
            }
        }

        // 3. Check whether any roll_phase or replay work is ready before cloning snapshots.
        let Some(ledger) = self.ledger.as_deref_mut() else {
            return;
        };
        if ledger.failed {
            return;
        }
        ledger.prune_closed_settled(timeline_frames, frames);
        if near_eviction {
            ledger.promote_candidate(oldest, &self.bands);
        }
        if let Some(run) = ledger.run.as_ref()
            && run.expected < oldest
        {
            ledger.run = None;
        }
        if let Some(phase) = ledger.phase.as_mut() {
            phase.prune_snapshots(oldest);
        }

        // Advance past any stretch that can no longer start from the in-memory window, is
        // still open (`!was_closed`), or exceeds `span > 128` (deferring long/open stretches to
        // post-Pass-1 24-core `replay_stretches_parallel` so Pass 1 never stalls in `win_wait`).
        let active_idx = loop {
            let Some(idx) = ledger.active_window_stretch_index() else {
                break None;
            };
            let stretch = &ledger.stretches[idx];
            let first = stretch.from.saturating_sub(1).max(1);
            let raw_last = (stretch.last_inconclusive + 1).min(timeline_frames);
            let was_closed = raw_last <= frames
                && (idx + 1 < ledger.stretches.len()
                    || ledger
                        .restart
                        .as_ref()
                        .is_some_and(|(at, _)| *at > stretch.last_inconclusive + 2));
            if stretch.last_inconclusive.saturating_sub(stretch.from) > 128
                || frames.saturating_sub(stretch.from) > 128 && !was_closed
            {
                ledger.stretches[idx].window_skipped = true;
                ledger.run = None;
                continue;
            }
            if !was_closed {
                if first < oldest && ledger.run.as_ref().is_none_or(|r| r.expected < oldest) {
                    ledger.stretches[idx].window_skipped = true;
                    ledger.run = None;
                    continue;
                }
                if !near_eviction {
                    ledger.run = None;
                    break None;
                }
            }
            let start = ledger.run.as_ref().map_or(first, |r| r.expected);
            if start >= oldest {
                break Some(idx);
            }
            ledger.stretches[idx].window_skipped = true;
            ledger.run = None;
        };

        let active_stretch = active_idx.map(|idx| &ledger.stretches[idx]);
        let roll_from = active_stretch.map_or_else(
            || ledger.restart.as_ref().map_or(1, |(n, _)| *n),
            |s| s.from,
        );
        let roll_trial_cap = active_stretch
            .and_then(|s| s.trials.first())
            .map_or(u32::MAX, |(t, _)| t.saturating_sub(1));
        let needs_roll = false;

        let stretch0 = if let Some(idx) = active_idx {
            let stretch = &ledger.stretches[idx];
            let first = stretch.from.saturating_sub(1).max(1);
            let raw_last = (stretch.last_inconclusive + 1).min(timeline_frames);
            let was_closed = raw_last <= frames
                && (idx + 1 < ledger.stretches.len()
                    || ledger
                        .restart
                        .as_ref()
                        .is_some_and(|(at, _)| *at > stretch.last_inconclusive + 2));
            let snap_last = if was_closed {
                raw_last.min(frames)
            } else {
                ledger.last_to_read(stretch, frames)
            };
            let start = ledger.run.as_ref().map_or(first, |r| r.expected);
            let can_start = start <= snap_last && start >= oldest;
            if can_start {
                let waits_from = first.min(stretch.from);
                let mut waits_for = Vec::new();
                let mut unreplayed = BTreeSet::new();
                for entry in &ledger.backlog {
                    if entry.number < waits_from {
                        continue;
                    }
                    if entry.number > stretch.last_inconclusive && entry.number > snap_last {
                        break;
                    }
                    if entry.bounds.is_none() {
                        if entry.number <= snap_last {
                            waits_for.push(entry.number);
                        }
                        if entry.number >= stretch.from
                            && entry.number <= stretch.last_inconclusive
                            && !ledger.replayed.contains_key(&entry.number)
                        {
                            unreplayed.insert(entry.number);
                        }
                    }
                }
                Some(StretchSnap {
                    from: stretch.from,
                    restart: stretch.restart.clone(),
                    trials: stretch.trials.clone(),
                    read: stretch.read,
                    was_closed,
                    snap_last,
                    waits_for,
                    unreplayed,
                })
            } else {
                None
            }
        } else {
            None
        };

        if !needs_roll && stretch0.is_none() {
            return;
        }

        let (slice_oldest, slice_last) = if !needs_roll && let Some(s) = &stretch0 {
            let first = s.from.saturating_sub(1).max(1);
            let start = ledger.run.as_ref().map_or(first, |r| r.expected);
            let lo = first.min(start).saturating_sub(16).max(oldest);
            let hi = s.snap_last.min(frames).max(lo);
            (lo, hi)
        } else {
            (oldest, frames)
        };
        let slice_start = (slice_oldest - oldest) as usize;
        let slice_end = ((slice_last - oldest) as usize + 1).min(w.pictures.len());
        let snap_pictures: Vec<Arc<Frame>> = w
            .pictures
            .iter()
            .skip(slice_start)
            .take(slice_end.saturating_sub(slice_start))
            .map(Arc::clone)
            .collect();

        let mut eviction_guard_oldest = slice_oldest.saturating_add(64);
        if let Some(s) = &stretch0
            && !s.was_closed
        {
            let guard = if s.from > oldest {
                s.snap_last.saturating_sub(20).max(oldest + 1)
            } else {
                s.snap_last.saturating_sub(32).max(oldest)
            };
            eviction_guard_oldest = eviction_guard_oldest.min(guard);
        }

        let min_from = stretch0
            .as_ref()
            .map_or(roll_from, |s| roll_from.min(s.from));
        let presence_base = min_from.saturating_sub(1);
        let presence = PresenceSlice::from_ledger(&ledger.presence, presence_base, frames);
        let phase = ledger.phase.take();
        let run = ledger.run.take();
        let rule_sets = ledger.rule_sets.clone();
        let viewing_condition = ledger.viewing_condition;

        let Some(timeline) = self.timeline.clone() else {
            ledger.phase = phase;
            ledger.run = run;
            return;
        };

        let job = Box::new(WindowJob {
            rule_sets,
            viewing_condition,
            format: self.format,
            bands: Arc::clone(&self.bands),
            timeline,
            patterns: self
                .patterns
                .iter()
                .map(|stage| RollPatternMeta {
                    key: stage.key,
                    band: stage.band,
                    peer: stage.peer.map(|p| (p.index, p.cutoff)),
                })
                .collect(),
            photometers: self
                .photometries
                .iter()
                .map(|p| Arc::clone(&p.photometer))
                .collect(),
            pictures: snap_pictures,
            snap_oldest: slice_oldest,
            near_eviction: needs_roll,
            roll_from,
            roll_trial_cap,
            phase,
            run,
            presence,
            stretch0,
        });

        if self.async_window.is_none() {
            self.async_window = AsyncWindowReplay::spawn();
        }
        let meta = InFlightMeta {
            eviction_guard_oldest,
        };
        if let Some(worker) = self.async_window.as_mut() {
            if let Err(job) = worker.submit(job, meta) {
                let no_cancel = AtomicBool::new(false);
                let out = run_window_job(*job, &no_cancel);
                self.merge_async_window_out(out);
            }
        } else {
            let no_cancel = AtomicBool::new(false);
            let out = run_window_job(*job, &no_cancel);
            self.merge_async_window_out(out);
        }
    }
}

impl Analyzer {
    pub(super) fn allow_retry(&mut self) {
        if let Some(ledger) = &mut self.ledger {
            ledger.exact = false;
        }
    }

    pub(super) fn replay_needs_retry(&self) -> bool {
        self.ledger.as_ref().is_some_and(|ledger| ledger.retry)
    }

    pub(super) fn retry_stretches(&mut self) -> Vec<(u32, u32)> {
        let mut lazy_out: Vec<(u32, u32)> = Vec::new();
        for lazy in [&mut self.lazy_red_share, &mut self.lazy_red_share_extra]
            .into_iter()
            .flatten()
        {
            lazy.reset_incomplete_sequential();
            let st = lazy.current_stretches();
            if !st.is_empty() {
                lazy_out = merge_sorted_stretches(&lazy_out, &st);
            }
        }
        let frames = self.timeline.as_ref().map_or(0, Timeline::frames);
        let Some(mut ledger) = self.ledger.take() else {
            return lazy_out;
        };
        let pattern_out = if ledger.retry {
            ledger.retry = false;
            let next = ledger.next;
            if next < ledger.stretches.len() {
                if !ledger.stretches[next].trials.is_empty() {
                    ledger.stretches[next].trials.remove(0);
                }
                let first = self
                    .trial_prefix_end(&ledger, &ledger.stretches[next])
                    .unwrap_or_else(|| ledger.stretches[next].from.saturating_sub(1).max(1));
                let last = (ledger.stretches[next].last_inconclusive + 1).min(frames);
                ledger.stretches[next].read = Some((first, last));
            } else {
                ledger.exact = true;
            }
            ledger.stretches[next..]
                .iter()
                .filter_map(|s| s.read)
                .collect()
        } else {
            Vec::new()
        };
        self.ledger = Some(ledger);
        merge_sorted_stretches(&pattern_out, &lazy_out)
    }

    fn take_over(&mut self, restart: &Restart) -> Option<()> {
        if restart.photometries.len() != self.photometries.len()
            || restart.stages.len() != self.patterns.len()
        {
            return None;
        }
        for (stage, seen) in self.photometries.iter_mut().zip(&restart.photometries) {
            stage.continue_from(seen);
        }
        self.ever_non_grey = restart.ever_non_grey;
        for (index, &(left, synced)) in restart.stages.iter().enumerate() {
            if left {
                let stand_in = self.patterns[index].stand_in?;
                let mut detector = self.patterns[stand_in.index].detector.clone()?;
                detector.key = self.patterns[index].key;
                self.patterns[index].detector = Some(detector);
                self.patterns[index].stand_in = None;
            }
            self.patterns[index].synced_with_peer = synced;
            self.patterns[index].synced_motion_with_peer = false;
            self.patterns[index].last_frame_pair_identical = false;
        }
        Some(())
    }

    /// Measures `frame` and, with `kept`, scans it for patterns and keeps the patterns of the
    /// frame before there.
    pub(super) fn analyse_patterns(
        &mut self,
        frame: &Frame,
        kept: Option<&mut Vec<Replayed>>,
    ) -> Result<(), AnalysisError> {
        debug_assert!(
            frame.stripe_lines().is_none(),
            "this pass reads patterns in the frame as it is"
        );
        let position = self.frames;
        if *frame.format() != self.format {
            return Err(AnalysisError::FormatChanged { frame: position });
        }
        let number = self
            .clock
            .advance(frame.timestamp())
            .map_err(|error| AnalysisError::from_clock(error, position))?;
        let keep_from = self.oldest_frame_reached().min(number.saturating_sub(1));
        if !self.measure_pattern_replay(frame, number) {
            self.measure(frame, number, keep_from);
        }
        if let Some(kept) = kept {
            self.check_patterns_keeping(frame.timestamp(), Some(kept));
        }
        self.frames += 1;
        Ok(())
    }

    /// Ends the video as [`Self::finish_at`] does and keeps the patterns of the last frame.
    pub(super) fn end_patterns(
        &mut self,
        stated: Option<Timestamp>,
        kept: &mut Vec<Replayed>,
    ) -> Result<(), AnalysisError> {
        self.end_last_frame(stated)?;
        if let Some(timeline) = self.timeline.as_ref() {
            measure_patterns(
                &mut self.patterns,
                &mut self.rules,
                timeline,
                timeline.end_of_newest(),
                frame_pixels(self.frame),
                self.gate,
                &self.bands,
                Some(kept),
            );
        }
        Ok(())
    }

    /// Hands held-back results up through frame `max_number` to the rule sets in frame order.
    fn drain_ledger_through(&mut self, max_number: u32) {
        let Some(ledger) = self.ledger.as_deref_mut() else {
            return;
        };
        let pixels = frame_pixels(self.frame);
        while let Some(entry) = ledger.backlog.front() {
            if entry.number > max_number
                || ledger
                    .sampled_pending
                    .front()
                    .is_some_and(|pending| entry.number >= pending.number)
            {
                break;
            }
            if let Some(bounds) = &entry.bounds {
                track_bounds(
                    &mut self.rules,
                    entry.number,
                    entry.reported,
                    pixels,
                    bounds,
                );
            } else {
                let Some(replayed) = ledger.replayed.remove(&entry.number) else {
                    break;
                };
                replayed.track(&mut self.rules, pixels, entry.reported);
            }
            ledger.backlog.pop_front();
        }
    }

    /// Hands the held-back results to the rule sets in frame order, up to the first frame
    /// that still waits for its detailed patterns.
    pub(super) fn drain_ledger(&mut self) {
        self.drain_ledger_through(u32::MAX);
    }

    /// Number of replay stretches currently pending after Pass 1.
    pub(super) fn pending_replay_stretch_count(&mut self) -> usize {
        self.flush_async_pattern_bounds();
        self.release_window();
        if let Some(lazy) = self.lazy_red_share.as_deref_mut() {
            lazy.ensure_planned(&mut self.rules, &mut self.red_cohorts, self.gate);
        }
        if let Some(extra) = self.lazy_red_share_extra.as_deref_mut() {
            extra.ensure_planned(&mut self.rules, &mut self.red_cohorts, self.gate);
        }
        let lazy_count = self.lazy_red_pending_stretch_count();
        let pattern_count = if let Some(ledger) = self.ledger.as_deref_mut() {
            ledger.prune_settled_stretches();
            ledger.stretches.len()
        } else {
            0
        };
        pattern_count + lazy_count
    }
}

/// Per-photometry stage group for fused `lum_q`-gated parallel witness checks.
struct WitnessPhotoGroup {
    photometer: Arc<crate::photometry::Photometer>,
    cutoffs: Vec<u32>,
    stages: Vec<WitnessStageSpec>,
    stage_mask: u16,
}

/// Optional cross-frame early-stop policy for [`witness_frames_parallel`] and
/// [`witness_frames_parallel_windowed`].
#[derive(Clone, Copy)]
enum WitnessStop<'a> {
    /// Witness every requested `(frame, stage)` pair.
    None,
    /// Stop witnessing ALL remaining stages and frames once ANY active stage finds `found == true`
    /// (used for backward empty-gap probing where a single non-empty stage invalidates the gap).
    AnyStageFound(&'a AtomicBool),
    /// Per-(window, stage) newest-first early-stop for coalesced pretrial batches: stage `i` on
    /// frame `k` skips witnessing once a strictly newer frame (`> k`) in `slots[i]` already found
    /// `found == true`. `slots[i] == u8::MAX` disables early-stop for stage `i` on that frame.
    WindowNewerFound {
        slots: [u8; 8],
        max_found: &'a [[AtomicU32; 16]],
    },
}

struct WitnessWorkerGuard<'a> {
    pool: &'a Mutex<Vec<ReplayBatchWorkerScratch>>,
    max_pool: usize,
    worker: Option<ReplayBatchWorkerScratch>,
}

impl Drop for WitnessWorkerGuard<'_> {
    fn drop(&mut self) {
        if let Some(mut w) = self.worker.take() {
            w.trim_cold();
            let mut guard = self
                .pool
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if guard.len() < self.max_pool {
                guard.push(w);
            }
        }
    }
}

fn build_witness_photo_groups(
    patterns: &[super::PatternStage],
    photometries: &[super::stages::PhotometryStage],
) -> Vec<WitnessPhotoGroup> {
    let mut groups: Vec<(usize, Vec<WitnessStageSpec>)> = Vec::new();
    let mut order: Vec<usize> = (0..patterns.len()).collect();
    order.sort_by_key(|&i| (patterns[i].peer.is_some(), i));
    for i in order {
        let stage = &patterns[i];
        if stage.detector.is_none() && stage.stand_in.is_none() {
            continue;
        }
        let spec = WitnessStageSpec {
            stage_index: i,
            key: stage.key,
            band: stage.band,
            peer: stage.peer.map(|p| (p.index, p.cutoff)),
        };
        let photo_idx = stage.key.photometry;
        if let Some((_, list)) = groups.iter_mut().find(|(pi, _)| *pi == photo_idx) {
            list.push(spec);
        } else {
            groups.push((photo_idx, vec![spec]));
        }
    }
    groups.sort_by_key(|(_, list)| std::cmp::Reverse(list.len()));
    groups
        .into_iter()
        .map(|(photo_idx, stages)| {
            let stage_mask = stages.iter().fold(0_u16, |acc, s| {
                if s.stage_index < 16 {
                    acc | (1_u16 << s.stage_index)
                } else {
                    acc
                }
            });
            WitnessPhotoGroup {
                photometer: Arc::clone(&photometries[photo_idx].photometer),
                cutoffs: photometries[photo_idx].cutoff_values(),
                stages,
                stage_mask,
            }
        })
        .collect()
}

/// Witnesses a single frame `wf` using a checked-out [`ReplayBatchWorkerScratch`] (reusing
/// `witness_lum`, `witness_lum_b`, `lum_q`, and `witness_lum_q_b` across calls to avoid per-frame
/// heap churn).
#[expect(
    clippy::too_many_arguments,
    reason = "single-frame witness kernel shared by parallel batches and synchronous fallbacks"
)]
#[expect(
    clippy::too_many_lines,
    reason = "handles dual-photo fused SDR, single-photo SDR, and exact HDR witness paths in one pool checkout"
)]
fn witness_single_frame(
    k: u32,
    raw_need_mask: u16,
    wf: &Frame,
    groups: &[WitnessPhotoGroup],
    format_width: usize,
    parallel_bands: Option<&Bands>,
    worker_pool: &Mutex<Vec<ReplayBatchWorkerScratch>>,
    max_pool: usize,
    stop: WitnessStop<'_>,
) -> Vec<(u32, usize, bool)> {
    if groups.is_empty() || format_width == 0 {
        return Vec::new();
    }
    let mut need_mask = raw_need_mask;
    match stop {
        WitnessStop::None => {}
        WitnessStop::AnyStageFound(aborted) => {
            if aborted.load(Ordering::Relaxed) {
                return Vec::new();
            }
        }
        WitnessStop::WindowNewerFound { slots, max_found } => {
            let mut m = need_mask;
            while m != 0 {
                let i = m.trailing_zeros() as usize;
                m &= m - 1;
                if i < slots.len() {
                    let slot = usize::from(slots[i]);
                    if slot < max_found.len() && k < max_found[slot][i].load(Ordering::Relaxed) {
                        need_mask &= !(1_u16 << i);
                    }
                }
            }
        }
    }
    if need_mask == 0 {
        return Vec::new();
    }
    let checked_out = worker_pool
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .pop()
        .unwrap_or_default();
    let mut guard = WitnessWorkerGuard {
        pool: worker_pool,
        max_pool,
        worker: Some(checked_out),
    };
    let worker = guard.worker.as_mut().expect("checked out");
    let use_parallel =
        parallel_bands.is_some_and(|b| b.width() == format_width && !b.is_single_threaded());
    let fallback_bands = (!use_parallel).then(|| Bands::new(format_width));
    let active_bands = if use_parallel {
        parallel_bands.expect("checked parallel_bands")
    } else {
        fallback_bands.as_ref().expect("fallback bands")
    };
    let pixels = wf.width() * wf.height();
    let is_8bit = wf.format().bit_depth.bits() == 8;
    let mut out: Vec<(u32, usize, bool)> = Vec::new();

    let record = |res: Vec<(usize, bool)>, out: &mut Vec<(u32, usize, bool)>| -> bool {
        let mut aborted_now = false;
        for (stage_idx, found) in res {
            if found {
                match stop {
                    WitnessStop::None => {}
                    WitnessStop::AnyStageFound(aborted) => {
                        aborted.store(true, Ordering::Relaxed);
                        aborted_now = true;
                    }
                    WitnessStop::WindowNewerFound { slots, max_found } => {
                        if stage_idx < slots.len() {
                            let slot = usize::from(slots[stage_idx]);
                            if slot < max_found.len() {
                                max_found[slot][stage_idx].fetch_max(k, Ordering::Relaxed);
                            }
                        }
                    }
                }
            }
            out.push((k, stage_idx, found));
        }
        aborted_now
    };

    let dual_needed = groups.len() == 2
        && is_8bit
        && (need_mask & groups[0].stage_mask) != 0
        && (need_mask & groups[1].stage_mask) != 0
        && groups[0].photometer.has_fast_own_8()
        && groups[1].photometer.has_fast_own_8();

    if dual_needed {
        let mut lum_a = core::mem::take(&mut worker.staging.witness_lum);
        let mut lum_b = core::mem::take(&mut worker.witness_lum_b);
        let mut lum_q_b = core::mem::take(&mut worker.witness_lum_q_b);
        lum_a.resize(pixels, 0);
        lum_b.resize(pixels, 0);
        worker.lum_q.resize(pixels, 0);
        lum_q_b.resize(pixels, 0);
        let (serial_a, serial_b) = super::stages::measure_dual_photo_plane_serial(
            wf,
            &groups[0].photometer,
            &groups[0].cutoffs,
            &groups[1].photometer,
            &groups[1].cutoffs,
            &mut worker.codes,
            &mut lum_a,
            Some(worker.lum_q.as_mut_slice()),
            None,
            &mut lum_b,
            Some(lum_q_b.as_mut_slice()),
            None,
        );
        if use_parallel && max_pool >= 2 {
            // Witness both photometries concurrently on the worker's existing `step_bands` pool
            // using a second scratch from `worker_pool` (capped by `max_pool`, zero extra RSS).
            let checked_out_b = worker_pool
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .pop()
                .unwrap_or_default();
            let mut guard_b = WitnessWorkerGuard {
                pool: worker_pool,
                max_pool,
                worker: Some(checked_out_b),
            };
            let worker_b = guard_b.worker.as_mut().expect("checked out");
            core::mem::swap(&mut worker_b.lum_q, &mut lum_q_b);
            let (res_a, res_b) = active_bands.join(
                || {
                    PatternDetector::witness_group_rm_q(
                        &groups[0].stages,
                        need_mask & groups[0].stage_mask,
                        &lum_a,
                        serial_a.lum_q_ok,
                        &serial_a.block_ranges,
                        format_width,
                        (serial_a.frame_min, serial_a.frame_max),
                        &serial_a.cutoff_mins,
                        worker,
                        active_bands,
                    )
                },
                || {
                    PatternDetector::witness_group_rm_q(
                        &groups[1].stages,
                        need_mask & groups[1].stage_mask,
                        &lum_b,
                        serial_b.lum_q_ok,
                        &serial_b.block_ranges,
                        format_width,
                        (serial_b.frame_min, serial_b.frame_max),
                        &serial_b.cutoff_mins,
                        worker_b,
                        active_bands,
                    )
                },
            );
            core::mem::swap(&mut worker_b.lum_q, &mut lum_q_b);
            drop(guard_b);
            let _ = record(res_a, &mut out);
            let _ = record(res_b, &mut out);
        } else {
            let res_a = PatternDetector::witness_group_rm_q(
                &groups[0].stages,
                need_mask & groups[0].stage_mask,
                &lum_a,
                serial_a.lum_q_ok,
                &serial_a.block_ranges,
                format_width,
                (serial_a.frame_min, serial_a.frame_max),
                &serial_a.cutoff_mins,
                worker,
                active_bands,
            );
            if !record(res_a, &mut out) {
                core::mem::swap(&mut worker.lum_q, &mut lum_q_b);
                let res_b = PatternDetector::witness_group_rm_q(
                    &groups[1].stages,
                    need_mask & groups[1].stage_mask,
                    &lum_b,
                    serial_b.lum_q_ok,
                    &serial_b.block_ranges,
                    format_width,
                    (serial_b.frame_min, serial_b.frame_max),
                    &serial_b.cutoff_mins,
                    worker,
                    active_bands,
                );
                core::mem::swap(&mut worker.lum_q, &mut lum_q_b);
                let _ = record(res_b, &mut out);
            }
        }
        worker.staging.witness_lum = lum_a;
        worker.witness_lum_b = lum_b;
        worker.witness_lum_q_b = lum_q_b;
        return out;
    }

    for g in groups {
        if matches!(stop, WitnessStop::AnyStageFound(aborted) if aborted.load(Ordering::Relaxed)) {
            break;
        }
        let g_need = need_mask & g.stage_mask;
        if g_need == 0 {
            continue;
        }
        let mut lum = core::mem::take(&mut worker.staging.witness_lum);
        lum.resize(pixels, 0);
        if is_8bit && g.photometer.has_fast_own_8() {
            worker.lum_q.resize(pixels, 0);
            let serial = super::stages::measure_photo_plane_serial(
                wf,
                &g.photometer,
                &g.cutoffs,
                &mut worker.codes,
                &mut lum,
                Some(worker.lum_q.as_mut_slice()),
                None,
            );
            let res = PatternDetector::witness_group_rm_q(
                &g.stages,
                g_need,
                &lum,
                serial.lum_q_ok,
                &serial.block_ranges,
                format_width,
                (serial.frame_min, serial.frame_max),
                &serial.cutoff_mins,
                worker,
                active_bands,
            );
            let _ = record(res, &mut out);
        } else {
            let mut blocks = core::mem::take(&mut worker.staging.witness_blocks);
            let (frame_min, frame_max) = if use_parallel {
                witness_frame_with_blocks(wf, &g.photometer, active_bands, &mut lum, &mut blocks)
            } else {
                witness_frame_with_blocks_serial(
                    wf,
                    &g.photometer,
                    &mut lum,
                    &mut blocks,
                    &mut worker.codes,
                )
            };
            let cutoff_mins: Vec<(u32, Option<u32>)> = g
                .cutoffs
                .iter()
                .map(|&c| {
                    let m = if frame_max < c {
                        None
                    } else if frame_min >= c {
                        Some(frame_min)
                    } else {
                        lum.iter().copied().filter(|&v| v >= c).min()
                    };
                    (c, m)
                })
                .collect();
            let res = PatternDetector::witness_group_rm_q(
                &g.stages,
                g_need,
                &lum,
                false,
                &blocks,
                format_width,
                (frame_min, frame_max),
                &cutoff_mins,
                worker,
                active_bands,
            );
            worker.staging.witness_blocks = blocks;
            let _ = record(res, &mut out);
        }
        worker.staging.witness_lum = lum;
    }
    out
}

/// Witnesses `frames` in parallel across `bands` using fused dual-photo YCbCr->RGB + `lum_q`
/// `rm_q` fast filtering + exact `u32` verification, sharing `worker_pool` capped at `max_pool`.
fn witness_frames_parallel(
    frames: Vec<(u32, u16, Arc<Frame>)>,
    groups: &[WitnessPhotoGroup],
    format_width: usize,
    bands: &Bands,
    worker_pool: &Mutex<Vec<ReplayBatchWorkerScratch>>,
    max_pool: usize,
    stop: WitnessStop<'_>,
) -> Vec<(u32, usize, bool)> {
    if frames.is_empty() || groups.is_empty() || format_width == 0 {
        return Vec::new();
    }
    if frames.len() == 1 {
        let (k, raw_need_mask, wf) = frames.into_iter().next().expect("len == 1");
        return witness_single_frame(
            k,
            raw_need_mask,
            &wf,
            groups,
            format_width,
            Some(bands),
            worker_pool,
            max_pool,
            stop,
        );
    }
    bands
        .run(frames, |(k, raw_need_mask, wf)| {
            witness_single_frame(
                k,
                raw_need_mask,
                &wf,
                groups,
                format_width,
                None,
                worker_pool,
                max_pool,
                stop,
            )
        })
        .into_iter()
        .flatten()
        .collect()
}

/// Witnesses coalesced pretrial `frames` in parallel across `bands` with per-(window, stage)
/// newest-first early-stop (`slots[i] == u8::MAX` disables early-stop for stage `i` on frame `k`).
fn witness_frames_parallel_windowed(
    frames: Vec<(u32, u16, [u8; 8], Arc<Frame>)>,
    groups: &[WitnessPhotoGroup],
    format_width: usize,
    bands: &Bands,
    worker_pool: &Mutex<Vec<ReplayBatchWorkerScratch>>,
    max_pool: usize,
    max_found: &[[AtomicU32; 16]],
) -> Vec<(u32, usize, bool)> {
    if frames.is_empty() || groups.is_empty() || format_width == 0 {
        return Vec::new();
    }
    if frames.len() == 1 {
        let (k, raw_need_mask, slots, wf) = frames.into_iter().next().expect("len == 1");
        return witness_single_frame(
            k,
            raw_need_mask,
            &wf,
            groups,
            format_width,
            Some(bands),
            worker_pool,
            max_pool,
            WitnessStop::WindowNewerFound { slots, max_found },
        );
    }
    bands
        .run(frames, |(k, raw_need_mask, slots, wf)| {
            witness_single_frame(
                k,
                raw_need_mask,
                &wf,
                groups,
                format_width,
                None,
                worker_pool,
                max_pool,
                WitnessStop::WindowNewerFound { slots, max_found },
            )
        })
        .into_iter()
        .flatten()
        .collect()
}

/// Backward probe endpoints (`probe_end`, exclusive) for [`Analyzer::replay_stretches_parallel`]'s
/// `probe_empty_gap`: dense `160`-frame stride up to `2,560` frames back, then `320`-frame stride
/// up to `24` probes total, always anchored at `trial_from` (`offset = 0`).
fn dense_probe_ends(stretch_from: u32, trial_from: u32, min_start: u32) -> Vec<u32> {
    const MAX_PROBES: usize = 24;
    const FINE_STRIDE: u32 = 160;
    const COARSE_STRIDE: u32 = 320;
    const FINE_LIMIT: u32 = 2_560;
    let min_probe_floor = min_start.max(stretch_from).saturating_add(32);
    let mut probe_ends = Vec::with_capacity(MAX_PROBES);
    probe_ends.push(trial_from);
    let mut offset = FINE_STRIDE;
    while probe_ends.len() < MAX_PROBES {
        let Some(p) = trial_from.checked_sub(offset) else {
            break;
        };
        if p <= min_probe_floor {
            break;
        }
        probe_ends.push(p);
        let step = if offset < FINE_LIMIT {
            FINE_STRIDE
        } else {
            COARSE_STRIDE
        };
        offset = offset.saturating_add(step);
    }
    probe_ends
}

/// Candidate verified restart frame numbers `r` inside `min_r..=max_r` (newest first) for
/// mid-stretch splitting across an inter-burst gap `(n_j, n_{j+1})`.
///
/// Caps at 4 targeted probes: `max_r` first when already known empty, then `-36`, `-96`, and the
/// gap midpoint `min_r.midpoint(max_r)`. If none yields a clean verified restart, `allow_mid_trial`
/// splits any `gap_len >= 500` gap without burning Phase-0 seeks.
#[cfg(test)]
fn mid_stretch_probe_candidates(min_r: u32, max_r: u32, max_r_known_empty: bool) -> Vec<u32> {
    const MAX_CANDIDATES: usize = 4;
    if min_r > max_r {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(MAX_CANDIDATES);
    let push_unique = |out: &mut Vec<u32>, v: u32| {
        if v >= min_r && v <= max_r && !out.contains(&v) && out.len() < MAX_CANDIDATES {
            out.push(v);
        }
    };
    if max_r_known_empty {
        push_unique(&mut out, max_r);
    }
    for onset_offset in [36_u32, 96_u32] {
        if let Some(p) = max_r.checked_sub(onset_offset) {
            push_unique(&mut out, p);
        }
    }
    push_unique(&mut out, min_r.midpoint(max_r));
    out
}

/// Presence-aware Phase-0 restart probe candidates inside `min_r..=max_r` (newest first).
///
/// For `gap_len >= 260` (notably `260..499f` gaps where speculative `mid_trial` is unsafe without
/// a verified anchor), probes up to 6 clean candidates spread across `(n_j + 32)..=max_r`,
/// specifically covering the last third (`-36`, `-80`, `-131` = `n_next - 132`, `-140`) plus the
/// gap midpoint, while skipping candidates whose restart window already has a known non-empty bit.
fn mid_stretch_probe_candidates_for_gap(
    min_r: u32,
    max_r: u32,
    gap_len: u32,
    max_r_known_empty: bool,
    mut is_clean: impl FnMut(u32) -> bool,
) -> Vec<u32> {
    if min_r > max_r {
        return Vec::new();
    }
    let max_candidates: usize = if gap_len >= 260 { 6 } else { 4 };
    let mut out = Vec::with_capacity(max_candidates);
    let mut push_clean = |v: u32| {
        if v >= min_r
            && v <= max_r
            && !out.contains(&v)
            && out.len() < max_candidates
            && is_clean(v)
        {
            out.push(v);
        }
    };
    if max_r_known_empty {
        push_clean(max_r);
    }
    if gap_len >= 260 {
        for onset_offset in [36_u32, 80_u32, 131_u32, 140_u32] {
            if let Some(p) = max_r.checked_sub(onset_offset) {
                push_clean(p);
            }
        }
        push_clean(min_r.midpoint(max_r));
        if let Some(p) = max_r.checked_sub(200) {
            push_clean(p);
        }
        let early = min_r.saturating_add(32);
        if early < max_r.saturating_sub(32) {
            push_clean(early);
        }
    } else {
        for onset_offset in [36_u32, 96_u32] {
            if let Some(p) = max_r.checked_sub(onset_offset) {
                push_clean(p);
            }
        }
        push_clean(min_r.midpoint(max_r));
    }
    out
}

/// Returns whether `lo..hi` contains at least `min_run` consecutive frames that are ALL proven
/// empty (`all_active_stages_empty`) ending within 16 frames of `hi`.
fn has_proven_empty_run_ending_near(
    presence_at: impl Fn(u32) -> u16,
    patterns: &[super::PatternStage],
    lo: u32,
    hi: u32,
    min_run: u32,
) -> bool {
    if hi <= lo || hi.saturating_sub(lo) < min_run {
        return false;
    }
    let min_end = hi.saturating_sub(16);
    let mut run = 0_u32;
    for k in lo..hi {
        if all_active_stages_empty(presence_at(k), patterns) {
            run += 1;
            if run >= min_run && k + 1 >= min_end {
                return true;
            }
        } else {
            run = 0;
        }
    }
    false
}

/// Returns whether `(n_j + 1)..n_next` contains at least `min_run` consecutive frames without any
/// known non-empty Pass-1 witness bit (so a verified empty-gap restart is plausible).
fn gap_has_long_probe_run(
    presence: &[u16],
    patterns: &[super::PatternStage],
    n_j: u32,
    n_next: u32,
    min_run: u32,
) -> bool {
    let mut run = 0_u32;
    for k in n_j.saturating_add(1)..n_next {
        let bits = presence.get(k as usize).copied().unwrap_or(0);
        if stage_has_non_empty_bit(bits, patterns) {
            run = 0;
        } else {
            run += 1;
            if run >= min_run {
                return true;
            }
        }
    }
    false
}

/// Estimates heavy `pipe` frames for LPT scheduling so stretches with long active tails launch
/// first instead of stretches whose raw span is mostly cheap pre-trial frames.
#[cfg(test)]
const fn estimated_pipe_frames(
    first_inconclusive: u32,
    full_first: u32,
    last: u32,
    has_trials: bool,
) -> u32 {
    if has_trials {
        last.saturating_sub(first_inconclusive)
            .saturating_add(200)
            .saturating_add(first_inconclusive.saturating_sub(full_first) / 16)
    } else {
        last.saturating_sub(full_first).saturating_add(1)
    }
}

/// The replay workers for `potential_plans` stretches: as many as asked for, but no more than
/// there are stretches, and at least one.
const fn replay_worker_count(
    requested_workers: usize,
    potential_plans: usize,
    _total_threads: usize,
) -> usize {
    let bounded = if requested_workers < potential_plans {
        requested_workers
    } else {
        potential_plans
    };
    if bounded > 1 { bounded } else { 1 }
}

/// Builds progressive fallback trial points (`n_next - 132`, `-400`, `-900`) after a
/// `VerifiedRestart` at `r`, matching [`ReplayLedger::note_inconclusive`].
fn trials_after_verified_restart(
    r: u32,
    n_next: u32,
    restart: &Arc<Restart>,
) -> Vec<(u32, Arc<Restart>)> {
    let mut trials = Vec::new();
    for &(min_span, dist) in &[(400_u32, 132_u32), (700, 400), (1_300, 900)] {
        if n_next > r.saturating_add(min_span) {
            let trial_from = n_next.saturating_sub(dist);
            if trial_from > r
                && trials
                    .last()
                    .is_none_or(|(prev_k, _)| *prev_k != trial_from)
            {
                trials.push((trial_from, Arc::clone(restart)));
            }
        }
    }
    trials
}

/// Returns whether Pass-1 `presence` witnessed an active pattern pixel in the 17-frame window
/// `trial_from.saturating_sub(16).max(plan_from)..=trial_from`, indicating Smart Trial Selection
/// is likely to reject this trial and fall back to a wider trial or full `pipe`.
fn trial_near_active(
    plan_from: u32,
    trial_from: u32,
    presence_at: impl Fn(u32) -> u16,
    patterns: &[super::PatternStage],
) -> bool {
    let near_lo = trial_from.saturating_sub(16).max(plan_from);
    (near_lo..=trial_from).any(|k| stage_has_non_empty_bit(presence_at(k), patterns))
}

/// Presence-aware LPT pipe-frame estimate using 3-state presence weighting
/// (`known_non_empty = 1.0`, `known_empty = 0.0`, `unknown = 0.4` or `0.1` before a trial with
/// proven-empty evidence) plus `inc_count` density weight.
///
/// Requires proven-empty evidence (`all_active_stages_empty`) in `tf.saturating_sub(64)..=tf`
/// before applying trial discounting for any stretch length so dense heavy stretches (such as
/// `2,444f` with `279` inconclusive frames) are never falsely discounted below sparse stretches.
fn estimated_pipe_frames_for_plan(
    from: u32,
    full_first: u32,
    last: u32,
    inc_count: u32,
    trials: &[(u32, Arc<Restart>)],
    presence_at: impl Fn(u32) -> u16,
    patterns: &[super::PatternStage],
) -> u32 {
    let clean_trial = trials
        .iter()
        .find(|&&(tf, _)| {
            if trial_near_active(from, tf, &presence_at, patterns) {
                return false;
            }
            let empty_lo = tf.saturating_sub(64).max(from);
            (empty_lo..=tf).any(|k| all_active_stages_empty(presence_at(k), patterns))
        })
        .map(|&(tf, _)| tf);
    let pretrial_span = clean_trial.map_or(0, |tf| tf.saturating_sub(full_first));
    let pre_trial_unknown_weight = if pretrial_span >= 1_000 { 2_u64 } else { 1_u64 };
    // Exact integer tenths (`clippy::float_arithmetic` denied):
    // - `known_non_empty` (any active stage code == 2): 10 (1.0)
    // - `known_empty` (all active stages code == 1):     0 (0.0)
    // - `unknown` before a proven-clean trial (`k < tf`): 2 (0.2) when `tf - full_first >= 1_000`
    //   (long serial decode+probe pretrial span), else 1 (0.1)
    // - `unknown` otherwise:                              4 (0.4)
    let mut weighted_tenths = 0_u64;
    for k in full_first..=last {
        let bits = presence_at(k);
        let w = if stage_has_non_empty_bit(bits, patterns) {
            10_u64
        } else if all_active_stages_empty(bits, patterns) {
            0_u64
        } else if clean_trial.is_some_and(|tf| k < tf) {
            pre_trial_unknown_weight
        } else {
            4_u64
        };
        weighted_tenths += w;
    }
    let weighted_frames = u32::try_from((weighted_tenths + 5) / 10).unwrap_or(u32::MAX);
    // Fixed probe/decode floor for long pretrial stretches (`>= 1_000` frames before `clean_trial`)
    // so serial FFmpeg decode + `probe_empty_gap` spans launch early alongside dense stretches
    // rather than finishing dead last at `active=1..2`.
    let pretrial_floor = if pretrial_span >= 1_000 {
        64_u32.saturating_add(pretrial_span / 32)
    } else {
        0
    };
    weighted_frames
        .saturating_add(inc_count.saturating_mul(4))
        .saturating_add(pretrial_floor)
        .max(1)
}

/// The fewest threads on which a replay worker measures the patterns of a frame for two photometric
/// models side by side while three or more workers are active.
const THREADS_FOR_TWO_MODELS: usize = 8;

/// Returns `Some((priority_threads, other_threads))` when `plan_scores[0]` clearly dominates
/// `plan_scores[1]` and splitting threads as
/// `priority_threads + (worker_count - 1) * other_threads <= total_threads`
/// speeds up the critical-path stretch without oversubscription or starving the other workers.
/// At `total_threads = 24, worker_count = 4`, allocates `9 + 5 + 5 + 5 = 24` instead of
/// `12 + 4 + 4 + 4` so Workers 1–3 finish in lockstep with Worker 0.
///
/// With `two_models`, see [`Analyzer::batches_two_models`], returns `None` when only equal pools
/// give every worker [`THREADS_FOR_TWO_MODELS`]. On the measured passage the smaller pools lost more
/// than the largest one gained. Why:
/// `docs/adr/0678-replay-workers-get-equal-pools-when-smaller-ones-cannot-measure-two-models-at-once.md`.
fn dominant_priority_split(
    plan_scores: &[u32],
    worker_count: usize,
    total_threads: usize,
    two_models: bool,
) -> Option<(usize, usize)> {
    if worker_count < 3 || plan_scores.len() < 2 {
        return None;
    }
    let per_worker = (total_threads / worker_count).max(1);
    let half = (total_threads / 2).max(1);
    if half <= per_worker {
        return None;
    }
    let s0 = plan_scores[0];
    let s1 = plan_scores[1];
    let dominant = s0 >= s1.saturating_mul(2)
        || (s0 >= 1_500 && u64::from(s0).saturating_mul(3) >= u64::from(s1).saturating_mul(5));
    if !dominant {
        return None;
    }
    let (priority, other) = if total_threads >= 16 && worker_count == 4 {
        let other = ((total_threads * 5) / 24)
            .max(per_worker.saturating_sub(1))
            .max(4);
        let priority = total_threads.saturating_sub((worker_count - 1) * other);
        (priority, other)
    } else {
        let other = total_threads.saturating_sub(half) / (worker_count - 1);
        (half, other)
    };
    if other < 4 || priority <= per_worker {
        return None;
    }
    if two_models && other < THREADS_FOR_TWO_MODELS && per_worker >= THREADS_FOR_TWO_MODELS {
        return None;
    }
    Some((priority.min(half), other))
}

/// Earliest frame `req_start` of the unbroken empty streak `req_start..=r` required for frame `r`
/// to satisfy [`note_restart_parts`]'s settled-window invariant (`req_start < oldest_within(r, span)`
/// for `MOTION_WINDOW` and every active stage's `time_on_screen`).
fn restart_window_start(
    timeline: &Timeline,
    patterns: &[super::PatternStage],
    r: u32,
) -> Option<u32> {
    if r < 2 {
        return None;
    }
    let oldest_motion = timeline.oldest_within(r, MOTION_WINDOW);
    if oldest_motion <= 1 {
        return None;
    }
    let mut req_start = oldest_motion - 1;
    let mut any_active = false;
    for stage in patterns {
        if stage.detector.is_none() && stage.stand_in.is_none() {
            continue;
        }
        any_active = true;
        let oldest_stage = timeline.oldest_within(r, stage.key.time_on_screen);
        if oldest_stage <= 1 {
            return None;
        }
        req_start = req_start.min(oldest_stage - 1);
    }
    (any_active && req_start >= 1 && req_start < r).then_some(req_start)
}

fn stage_has_non_empty_bit(bits: u16, patterns: &[super::PatternStage]) -> bool {
    patterns.iter().enumerate().take(8).any(|(i, stage)| {
        (stage.detector.is_some() || stage.stand_in.is_some()) && ((bits >> (2 * i)) & 3) == 2
    })
}

fn all_active_stages_empty(bits: u16, patterns: &[super::PatternStage]) -> bool {
    patterns.iter().enumerate().take(8).all(|(i, stage)| {
        (stage.detector.is_none() && stage.stand_in.is_none()) || ((bits >> (2 * i)) & 3) == 1
    })
}

fn merge_presence_maps(dst: &mut BTreeMap<u32, u16>, src: &BTreeMap<u32, u16>) {
    for (&k, &src_bits) in src {
        if src_bits == 0 {
            continue;
        }
        dst.entry(k)
            .and_modify(|dst_bits| {
                for i in 0..8 {
                    let shift = 2 * i;
                    let s = (src_bits >> shift) & 3;
                    if s != 0 && (*dst_bits >> shift).trailing_zeros() >= 2 {
                        *dst_bits |= s << shift;
                    }
                }
            })
            .or_insert(src_bits);
    }
}

fn group_clears_plateau(
    lum: &[u32],
    frame_min: u32,
    frame_max: u32,
    stages: &[WitnessStageSpec],
    worker_bands: &Bands,
) -> bool {
    let mut checked: Vec<CriticalDifference> = Vec::new();
    for st in stages {
        let crit = st.key.critical_difference;
        if checked.contains(&crit) {
            continue;
        }
        checked.push(crit);
        if crit.has_possible_edge(frame_min, frame_max)
            && !clears_plateau_slice(lum, crit, worker_bands)
        {
            return false;
        }
    }
    true
}

/// Witnesses candidate restart frame `r` across all active [`WitnessPhotoGroup`]s in a single
/// luminance pass, verifying BOTH empty pattern maps AND [`clears_plateau_slice`].
///
/// Always appends every witnessed `(r, stage, found)` pair to `witnessed_out` so callers retain
/// exact presence bits even when `r` is rejected. Returns `Some(group_lums)` (one luminance plane
/// per group, for subsequent `!repeated` comparison against frame `r - 1`) ONLY when every active
/// stage has an empty pattern map AND clears plateau on frame `r`.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "single-frame restart verification fusing dual-photo witness + clears_plateau_slice"
)]
fn witness_frame_for_restart(
    r: u32,
    raw_need_mask: u16,
    frame: &Frame,
    groups: &[WitnessPhotoGroup],
    format_width: usize,
    worker_bands: &Bands,
    worker_pool: &Mutex<Vec<ReplayBatchWorkerScratch>>,
    max_pool: usize,
    witnessed_out: &mut Vec<(u32, usize, bool)>,
) -> Option<Vec<Vec<u32>>> {
    if groups.is_empty() || format_width == 0 {
        return None;
    }
    let checked_out = worker_pool
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .pop()
        .unwrap_or_default();
    let mut guard = WitnessWorkerGuard {
        pool: worker_pool,
        max_pool,
        worker: Some(checked_out),
    };
    let worker = guard.worker.as_mut().expect("checked out");
    let local_bands = Bands::new(format_width);
    let pixels = frame.width() * frame.height();
    let is_8bit = frame.format().bit_depth.bits() == 8;

    let dual_fast = groups.len() == 2
        && is_8bit
        && groups[0].photometer.has_fast_own_8()
        && groups[1].photometer.has_fast_own_8();
    if dual_fast {
        let need_a = raw_need_mask & groups[0].stage_mask;
        let need_b = raw_need_mask & groups[1].stage_mask;
        let mut lum_a = core::mem::take(&mut worker.staging.witness_lum);
        let mut lum_b = core::mem::take(&mut worker.witness_lum_b);
        let mut lum_q_b = core::mem::take(&mut worker.witness_lum_q_b);
        lum_a.resize(pixels, 0);
        lum_b.resize(pixels, 0);
        if need_a != 0 {
            worker.lum_q.resize(pixels, 0);
        }
        if need_b != 0 {
            lum_q_b.resize(pixels, 0);
        }
        let (serial_a, serial_b) = super::stages::measure_dual_photo_plane_serial(
            frame,
            &groups[0].photometer,
            &groups[0].cutoffs,
            &groups[1].photometer,
            &groups[1].cutoffs,
            &mut worker.codes,
            &mut lum_a,
            (need_a != 0).then_some(worker.lum_q.as_mut_slice()),
            None,
            &mut lum_b,
            (need_b != 0).then_some(lum_q_b.as_mut_slice()),
            None,
        );
        let mut ok = true;
        if need_a != 0 {
            let res_a = PatternDetector::witness_group_rm_q(
                &groups[0].stages,
                need_a,
                &lum_a,
                serial_a.lum_q_ok,
                &serial_a.block_ranges,
                format_width,
                (serial_a.frame_min, serial_a.frame_max),
                &serial_a.cutoff_mins,
                worker,
                &local_bands,
            );
            for (stage_idx, found) in res_a {
                witnessed_out.push((r, stage_idx, found));
                if found {
                    ok = false;
                }
            }
        }
        if ok
            && !group_clears_plateau(
                &lum_a,
                serial_a.frame_min,
                serial_a.frame_max,
                &groups[0].stages,
                worker_bands,
            )
        {
            ok = false;
        }
        if ok && need_b != 0 {
            core::mem::swap(&mut worker.lum_q, &mut lum_q_b);
            let res_b = PatternDetector::witness_group_rm_q(
                &groups[1].stages,
                need_b,
                &lum_b,
                serial_b.lum_q_ok,
                &serial_b.block_ranges,
                format_width,
                (serial_b.frame_min, serial_b.frame_max),
                &serial_b.cutoff_mins,
                worker,
                &local_bands,
            );
            core::mem::swap(&mut worker.lum_q, &mut lum_q_b);
            for (stage_idx, found) in res_b {
                witnessed_out.push((r, stage_idx, found));
                if found {
                    ok = false;
                }
            }
        }
        if ok
            && !group_clears_plateau(
                &lum_b,
                serial_b.frame_min,
                serial_b.frame_max,
                &groups[1].stages,
                worker_bands,
            )
        {
            ok = false;
        }
        let result = ok.then(|| vec![lum_a.clone(), lum_b.clone()]);
        worker.staging.witness_lum = lum_a;
        worker.witness_lum_b = lum_b;
        worker.witness_lum_q_b = lum_q_b;
        return result;
    }

    let mut group_lums = Vec::with_capacity(groups.len());
    for g in groups {
        let g_need = raw_need_mask & g.stage_mask;
        let mut lum = core::mem::take(&mut worker.staging.witness_lum);
        lum.resize(pixels, 0);
        let mut ok = true;
        if is_8bit && g.photometer.has_fast_own_8() {
            if g_need != 0 {
                worker.lum_q.resize(pixels, 0);
            }
            let serial = super::stages::measure_photo_plane_serial(
                frame,
                &g.photometer,
                &g.cutoffs,
                &mut worker.codes,
                &mut lum,
                (g_need != 0).then_some(worker.lum_q.as_mut_slice()),
                None,
            );
            if g_need != 0 {
                let res = PatternDetector::witness_group_rm_q(
                    &g.stages,
                    g_need,
                    &lum,
                    serial.lum_q_ok,
                    &serial.block_ranges,
                    format_width,
                    (serial.frame_min, serial.frame_max),
                    &serial.cutoff_mins,
                    worker,
                    &local_bands,
                );
                for (stage_idx, found) in res {
                    witnessed_out.push((r, stage_idx, found));
                    if found {
                        ok = false;
                    }
                }
            }
            if ok
                && !group_clears_plateau(
                    &lum,
                    serial.frame_min,
                    serial.frame_max,
                    &g.stages,
                    worker_bands,
                )
            {
                ok = false;
            }
        } else {
            let mut blocks = core::mem::take(&mut worker.staging.witness_blocks);
            let (frame_min, frame_max) = witness_frame_with_blocks_serial(
                frame,
                &g.photometer,
                &mut lum,
                &mut blocks,
                &mut worker.codes,
            );
            if g_need != 0 {
                let cutoff_mins: Vec<(u32, Option<u32>)> = g
                    .cutoffs
                    .iter()
                    .map(|&c| {
                        let m = if frame_max < c {
                            None
                        } else if frame_min >= c {
                            Some(frame_min)
                        } else {
                            lum.iter().copied().filter(|&v| v >= c).min()
                        };
                        (c, m)
                    })
                    .collect();
                let res = PatternDetector::witness_group_rm_q(
                    &g.stages,
                    g_need,
                    &lum,
                    false,
                    &blocks,
                    format_width,
                    (frame_min, frame_max),
                    &cutoff_mins,
                    worker,
                    &local_bands,
                );
                for (stage_idx, found) in res {
                    witnessed_out.push((r, stage_idx, found));
                    if found {
                        ok = false;
                    }
                }
            }
            worker.staging.witness_blocks = blocks;
            if ok && !group_clears_plateau(&lum, frame_min, frame_max, &g.stages, worker_bands) {
                ok = false;
            }
        }
        if ok {
            group_lums.push(lum.clone());
        }
        worker.staging.witness_lum = lum;
        if !ok {
            return None;
        }
    }
    Some(group_lums)
}

/// Returns `true` if `frame_prev` has identical luminance to `group_lums[gi]` under ANY active
/// photometry group (matching `photo.same_luminance_as_before` -> `snap.repeated == true`).
fn frame_matches_any_group_luminance(
    frame_prev: &Frame,
    group_lums: &[Vec<u32>],
    groups: &[WitnessPhotoGroup],
    worker_pool: &Mutex<Vec<ReplayBatchWorkerScratch>>,
    max_pool: usize,
) -> bool {
    if groups.is_empty() || groups.len() != group_lums.len() {
        return true;
    }
    let checked_out = worker_pool
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .pop()
        .unwrap_or_default();
    let mut guard = WitnessWorkerGuard {
        pool: worker_pool,
        max_pool,
        worker: Some(checked_out),
    };
    let worker = guard.worker.as_mut().expect("checked out");
    let pixels = frame_prev.width() * frame_prev.height();
    let is_8bit = frame_prev.format().bit_depth.bits() == 8;

    let dual_fast = groups.len() == 2
        && is_8bit
        && groups[0].photometer.has_fast_own_8()
        && groups[1].photometer.has_fast_own_8();
    if dual_fast {
        let mut lum_a = core::mem::take(&mut worker.staging.witness_lum);
        let mut lum_b = core::mem::take(&mut worker.witness_lum_b);
        lum_a.resize(pixels, 0);
        lum_b.resize(pixels, 0);
        let _ = super::stages::measure_dual_photo_plane_serial(
            frame_prev,
            &groups[0].photometer,
            &groups[0].cutoffs,
            &groups[1].photometer,
            &groups[1].cutoffs,
            &mut worker.codes,
            &mut lum_a,
            None,
            None,
            &mut lum_b,
            None,
            None,
        );
        let repeated = lum_a == group_lums[0] || lum_b == group_lums[1];
        worker.staging.witness_lum = lum_a;
        worker.witness_lum_b = lum_b;
        return repeated;
    }

    for (g, expected_lum) in groups.iter().zip(group_lums) {
        let mut lum = core::mem::take(&mut worker.staging.witness_lum);
        lum.resize(pixels, 0);
        if is_8bit && g.photometer.has_fast_own_8() {
            let _ = super::stages::measure_photo_plane_serial(
                frame_prev,
                &g.photometer,
                &g.cutoffs,
                &mut worker.codes,
                &mut lum,
                None,
                None,
            );
        } else {
            let mut blocks = core::mem::take(&mut worker.staging.witness_blocks);
            let _ = witness_frame_with_blocks_serial(
                frame_prev,
                &g.photometer,
                &mut lum,
                &mut blocks,
                &mut worker.codes,
            );
            worker.staging.witness_blocks = blocks;
        }
        let same = lum == *expected_lum;
        worker.staging.witness_lum = lum;
        if same {
            return true;
        }
    }
    false
}

/// Two-slot atomic lease for half-machine thread pools (`2 × (N/2)` threads when `active == 2`).
///
/// Guarantees that at most two active workers ever hold disjoint half-sized pools concurrently
/// (zero oversubscription and zero shared-pool serialization), lazily creating each pool on first
/// claim and releasing slots via RAII [`HalfPoolLease`] even on early return or panic.
struct HalfPoolSlots {
    width: usize,
    half_threads: usize,
    claimed: AtomicU8,
    pools: [OnceLock<Option<Arc<Bands>>>; 2],
}

struct HalfPoolLease<'a> {
    slots: &'a HalfPoolSlots,
    slot: usize,
    pool: Arc<Bands>,
}

impl Drop for HalfPoolLease<'_> {
    fn drop(&mut self) {
        self.slots
            .claimed
            .fetch_and(!(1_u8 << self.slot), Ordering::Release);
    }
}

impl HalfPoolSlots {
    const fn new(width: usize, half_threads: usize) -> Self {
        Self {
            width,
            half_threads,
            claimed: AtomicU8::new(0),
            pools: [OnceLock::new(), OnceLock::new()],
        }
    }

    fn claim_max(&self, max_slots: usize) -> Option<HalfPoolLease<'_>> {
        struct SlotRelease<'a>(&'a AtomicU8, usize, bool);
        impl Drop for SlotRelease<'_> {
            fn drop(&mut self) {
                if self.2 {
                    self.0.fetch_and(!(1_u8 << self.1), Ordering::Release);
                }
            }
        }
        if max_slots == 0 {
            return None;
        }
        let mut cur = self.claimed.load(Ordering::Acquire);
        let slot = loop {
            let bit = if cur & 1 == 0 {
                0_usize
            } else if max_slots >= 2 && cur & 2 == 0 {
                1_usize
            } else {
                return None;
            };
            let next = cur | (1_u8 << bit);
            match self
                .claimed
                .compare_exchange_weak(cur, next, Ordering::AcqRel, Ordering::Acquire)
            {
                Ok(_) => break bit,
                Err(observed) => cur = observed,
            }
        };
        let mut release = SlotRelease(&self.claimed, slot, true);
        let pool = self.pools[slot]
            .get_or_init(|| {
                core::num::NonZeroUsize::new(self.half_threads)
                    .and_then(|n| Bands::with_threads(self.width, n).ok())
                    .map(Arc::new)
            })
            .as_ref()
            .map(Arc::clone)?;
        release.2 = false;
        Some(HalfPoolLease {
            slots: self,
            slot,
            pool,
        })
    }
}

/// A batch that is being measured, or is measured and waits for the detectors.
struct BatchAhead {
    result: mpsc::Receiver<super::PrecomputedReplayBatch>,
    frames: u64,
    /// The frames of it that can become a picture of the report.
    retained: Vec<(u32, Arc<Frame>)>,
}

/// Has a batch measured on the given pool and returns without waiting for it.
type StartBatch<'a> = dyn Fn(
        super::PreparedReplayBatch<'static>,
        &Arc<Bands>,
    ) -> mpsc::Receiver<super::PrecomputedReplayBatch>
    + Sync
    + 'a;

/// Per-worker graduated thread-pool selector (`active >= 3 -> worker` or priority slot 0,
/// `active == 2 -> half`, `active <= 1 -> shared`).
struct WorkerBands<'a> {
    worker: Arc<Bands>,
    shared: &'a Arc<Bands>,
    active_workers: &'a AtomicUsize,
    half_slots: Option<&'a HalfPoolSlots>,
    half_lease: RefCell<Option<HalfPoolLease<'a>>>,
    priority_mode: bool,
    is_priority_worker: bool,
    priority_worker_active: Option<&'a AtomicBool>,
}

impl<'a> WorkerBands<'a> {
    #[cfg(test)]
    fn new(
        worker: Arc<Bands>,
        shared: &'a Arc<Bands>,
        active_workers: &'a AtomicUsize,
        half_slots: Option<&'a HalfPoolSlots>,
    ) -> Self {
        Self::new_with_priority(
            worker,
            shared,
            active_workers,
            half_slots,
            false,
            false,
            None,
        )
    }

    fn new_with_priority(
        worker: Arc<Bands>,
        shared: &'a Arc<Bands>,
        active_workers: &'a AtomicUsize,
        half_slots: Option<&'a HalfPoolSlots>,
        priority_mode: bool,
        is_priority_worker: bool,
        priority_worker_active: Option<&'a AtomicBool>,
    ) -> Self {
        Self {
            worker,
            shared,
            active_workers,
            half_slots,
            half_lease: RefCell::new(None),
            priority_mode,
            is_priority_worker,
            priority_worker_active,
        }
    }

    /// Switches the priority worker back to a normal worker pool after completing its dominant
    /// first stretch, dropping any held half-pool lease and clearing `is_priority_worker`.
    fn release_priority(&mut self, normal_worker: Arc<Bands>) {
        *self.half_lease.borrow_mut() = None;
        self.worker = normal_worker;
        self.is_priority_worker = false;
    }

    /// Selects the active thread pool for the current `active_workers` count, releasing any
    /// half-pool lease when upgrading to `shared` or returning to `worker`. A batch that is still
    /// being measured then finishes on the pool it started on, beside the work on the new one.
    fn select(&self) -> (Arc<Bands>, usize) {
        let active = self.active_workers.load(Ordering::Acquire).max(1);
        if active <= 1 {
            *self.half_lease.borrow_mut() = None;
            return (Arc::clone(self.shared), active);
        }
        if let Some(slots) = self.half_slots {
            let max_slots = if active == 2 {
                2
            } else {
                usize::from(
                    self.priority_mode
                        && !self.is_priority_worker
                        && active == 3
                        && self
                            .priority_worker_active
                            .is_some_and(|flag| !flag.load(Ordering::Acquire)),
                )
            };
            if max_slots > 0 {
                let mut lease = self.half_lease.borrow_mut();
                if lease.as_ref().is_some_and(|held| held.slot >= max_slots) {
                    *lease = None;
                }
                if lease.is_none() {
                    *lease = slots.claim_max(max_slots);
                }
                if let Some(held) = lease.as_ref() {
                    return (Arc::clone(&held.pool), active);
                }
            } else {
                *self.half_lease.borrow_mut() = None;
            }
        }
        (Arc::clone(&self.worker), active)
    }
}

/// Maximum retained full-frame and compact map buffers shared across concurrent parallel replay
/// workers without mid-batch trimming, so one worker's batch end does not evict warm maps another
/// worker still needs. See
/// `docs/adr/0711-share-one-six-entry-map-buffer-pool-across-parallel-replay-workers.md`.
pub(super) const SHARED_REPLAY_MAP_POOL_CAP: usize = 6;

impl Analyzer {
    /// Whether the replay measures the frames of this video in batches and for two photometric
    /// models, such as those of ITU-R and of Ofcom on SDR video. Only then does it take
    /// [`THREADS_FOR_TWO_MODELS`] to measure both models side by side while three or more workers
    /// are active.
    fn batches_two_models(&self) -> bool {
        self.can_batch_pattern_replay()
            && self
                .patterns
                .windows(2)
                .any(|pair| pair[0].key.photometry != pair[1].key.photometry)
    }

    /// Replays all independent pattern stretches concurrently across `workers` threads,
    /// sharing `self.bands` so Rayon automatically load-balances across all P- and E-cores
    /// and expands remaining long stretches to the full thread pool. Returns `true` when
    /// parallel replay ran here.
    #[expect(
        clippy::too_many_lines,
        reason = "parallel stretch scheduler owns the shared ledger, work queue, and worker merge"
    )]
    pub(super) fn replay_stretches_parallel<R, MakeReader, ReadStretch, Verify>(
        &mut self,
        stated: Option<Timestamp>,
        workers: usize,
        make_reader: &MakeReader,
        read_stretch: &ReadStretch,
        verify: &Verify,
        capture: Option<&(dyn Fn(u64, Arc<Frame>) + Sync)>,
    ) -> bool
    where
        MakeReader: Fn() -> R + Sync,
        ReadStretch: Fn(
                &mut R,
                u64,
                u64,
                Option<Timestamp>,
                &dyn Fn(u64) -> bool,
                &mut dyn FnMut(u64, Option<Frame>) -> bool,
            ) + Sync,
        Verify: Fn(u64, &Frame) -> bool + Sync,
    {
        struct StretchOutcome {
            replayed: Vec<(u32, Replayed)>,
            measured_end: Option<i128>,
            failed: bool,
        }

        enum Attempt {
            Done(StretchOutcome),
            Retry,
        }

        enum GapSplit {
            VerifiedRestart(u32),
            VerifiedMidTrial(u32),
        }

        struct CoalescedFrame {
            mask: u16,
            slots: [u8; 8],
            rank: u32,
            frame: Arc<Frame>,
        }

        struct StretchPlan {
            stretch_idx: usize,
            from: u32,
            restart: Option<Arc<Restart>>,
            first_inconclusive: u32,
            last_inconclusive: u32,
            inc_count: u32,
            trials: Vec<(u32, Arc<Restart>)>,
            full_first: u32,
            last: u32,
        }

        struct RecycledReplayScratch {
            scratches: Vec<Option<crate::pattern::ReplayScratch>>,
            pattern_staging: crate::pattern::Staging,
        }

        struct WorkerReuse {
            recycled: Option<RecycledReplayScratch>,
        }

        struct ActiveWorkerGuard<'a>(&'a AtomicUsize);
        impl Drop for ActiveWorkerGuard<'_> {
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::AcqRel);
            }
        }

        struct PriorityWorkerGuard<'a>(Option<&'a AtomicBool>);
        impl PriorityWorkerGuard<'_> {
            fn release(&mut self) {
                if let Some(flag) = self.0.take() {
                    flag.store(false, Ordering::Release);
                }
            }
        }
        impl Drop for PriorityWorkerGuard<'_> {
            fn drop(&mut self) {
                self.release();
            }
        }

        struct ReplayStillTracker<'a> {
            stills: PatternStills,
            recent_frames: VecDeque<(u32, Arc<Frame>)>,
            gate: super::Gate,
            timeline: &'a Timeline,
            frame_pixels: u64,
            capture: &'a (dyn Fn(u64, Arc<Frame>) + Sync),
        }

        impl<'a> ReplayStillTracker<'a> {
            fn new(
                specs: &[(PatternRule, usize, Vec<LenientReading>)],
                gate: super::Gate,
                timeline: &'a Timeline,
                frame_pixels: u64,
                capture: &'a (dyn Fn(u64, Arc<Frame>) + Sync),
            ) -> Self {
                let rules = specs.iter().map(|(rule, detector, evaluated)| {
                    PatternRuleState::new(*rule, *detector, evaluated.clone())
                });
                Self {
                    stills: PatternStills::new(rules.collect()),
                    recent_frames: VecDeque::new(),
                    gate,
                    timeline,
                    frame_pixels,
                    capture,
                }
            }

            fn note_frame(&mut self, number: u32, frame: Arc<Frame>) {
                self.recent_frames.push_back((number, frame));
            }

            fn observe(&mut self, measured: u32, item: &Replayed) {
                let reported = self.gate.reports(FrameTime {
                    frame: self.gate.position(measured),
                    timestamp: self.timeline.timestamp(measured),
                });
                while self
                    .recent_frames
                    .front()
                    .is_some_and(|&(number, _)| number < measured)
                {
                    self.recent_frames.pop_front();
                }
                let frame = self
                    .recent_frames
                    .pop_front_if(|&mut (number, _)| number == measured);
                self.stills.observe(
                    measured,
                    item,
                    reported,
                    self.frame_pixels,
                    frame.as_ref().map(|(_, frame)| frame),
                    &mut |number, frame| (self.capture)(self.gate.position(number), frame),
                );
            }

            /// The stretch is measured. A failure still open ends with its last frame.
            fn finish(self) {
                let (gate, capture) = (self.gate, self.capture);
                self.stills
                    .finish(&mut |number, frame| capture(gate.position(number), frame));
            }
        }

        self.flush_async_pattern_bounds();
        self.release_window();
        if let Some(lazy) = self.lazy_red_share.as_deref_mut() {
            lazy.ensure_planned(&mut self.rules, &mut self.red_cohorts, self.gate);
        }
        if let Some(extra) = self.lazy_red_share_extra.as_deref_mut() {
            extra.ensure_planned(&mut self.rules, &mut self.red_cohorts, self.gate);
        }
        let lazy_pending = self.lazy_red_pending_stretch_count();
        if self.timeline.is_none() && lazy_pending == 0 {
            return false;
        }
        let Some(mut ledger) = self.ledger.take() else {
            return false;
        };
        ledger.prune_settled_stretches();
        if (ledger.stretches.is_empty() && lazy_pending == 0) || workers <= 1 {
            self.ledger = Some(ledger);
            return false;
        }
        ledger.bound_scratches = Vec::new();
        self.release_pass1_buffers();
        if lazy_pending > 0 {
            if let Some(mut lazy) = self.lazy_red_share.take() {
                let ok = lazy.resolve_with_reader(
                    make_reader,
                    read_stretch,
                    verify,
                    &mut self.rules,
                    &mut self.red_cohorts,
                    self.gate,
                    &self.bands,
                );
                if !ok {
                    self.lazy_red_share = Some(lazy);
                    self.unresolved = true;
                    self.ledger = Some(ledger);
                    return true;
                }
                if lazy.is_settled() {
                    lazy.release_pass1_buffers();
                }
                self.lazy_red_share = Some(lazy);
            }
            if let Some(mut extra) = self.lazy_red_share_extra.take() {
                let ok = extra.resolve_with_reader(
                    make_reader,
                    read_stretch,
                    verify,
                    &mut self.rules,
                    &mut self.red_cohorts,
                    self.gate,
                    &self.bands,
                );
                if !ok {
                    self.lazy_red_share_extra = Some(extra);
                    self.unresolved = true;
                    self.ledger = Some(ledger);
                    return true;
                }
                if extra.is_settled() {
                    extra.release_pass1_buffers();
                }
                self.lazy_red_share_extra = Some(extra);
            }
        }
        if ledger.stretches.is_empty() {
            self.ledger = Some(ledger);
            return true;
        }
        if !self.pass1_flashes_finished {
            self.release_pass1_buffers();
        }
        let Some(timeline) = self.timeline.as_ref() else {
            self.ledger = Some(ledger);
            return false;
        };
        ledger.stated = stated;
        ledger.next = 0;
        let frames = timeline.frames();
        let format = self.format;
        let shared_bands = Arc::clone(&self.bands);
        let total_threads = shared_bands.thread_count().max(1);
        let max_worker_pool = (self.photometries.len().max(1) * 6).min(total_threads);
        let shared_worker_pool: Mutex<Vec<ReplayBatchWorkerScratch>> =
            Mutex::new(Vec::with_capacity(max_worker_pool));
        let shared_map_pool = Arc::new(crate::pattern::MapBufferPool::with_cap(
            SHARED_REPLAY_MAP_POOL_CAP,
        ));
        let witness_groups = build_witness_photo_groups(&self.patterns, &self.photometries);
        let split_restart = Arc::new(Restart {
            photometries: self
                .photometries
                .iter()
                .map(super::stages::PhotometryStage::video_wide)
                .collect(),
            ever_non_grey: self.ever_non_grey,
            stages: self
                .patterns
                .iter()
                .map(|stage| {
                    (
                        stage.stand_in.is_none() && stage.peer.is_some(),
                        stage.synced_with_peer,
                    )
                })
                .collect(),
        });

        let rule_sets = ledger.rule_sets.as_slice();
        let viewing_condition = ledger.viewing_condition;
        let ledger_stated = ledger.stated;
        let ledger_exact = ledger.exact;
        let stretches = ledger.stretches.as_slice();
        let backlog = &ledger.backlog;
        let replayed_already = &ledger.replayed;
        let presence = ledger.presence.as_slice();
        let patterns_ref = self.patterns.as_slice();
        let active_stage_mask: u16 =
            patterns_ref
                .iter()
                .take(8)
                .enumerate()
                .fold(0_u16, |acc, (i, stage)| {
                    if stage.detector.is_some() || stage.stand_in.is_some() {
                        acc | (3 << (2 * i))
                    } else {
                        acc
                    }
                });
        let format_width = usize::try_from(format.width).unwrap_or(0);
        let frame_px = u64::from(format.width) * u64::from(format.height);
        let gate = self.gate;
        let pattern_rule_specs: Vec<(PatternRule, usize, Vec<LenientReading>)> =
            if capture.is_some() {
                self.rules
                    .iter()
                    .filter_map(|r| {
                        let p = r.pattern.as_ref()?;
                        let rule = r.rule_set.pattern?;
                        Some((rule, p.detector, r.evaluated.clone()))
                    })
                    .collect()
            } else {
                Vec::new()
            };

        // Extract exact sorted unsettled inconclusive frame numbers `I = [n_1, ..., n_m]` per
        // stretch and locate candidate inter-burst gaps `n_{j+1} - n_j >= 200` for mid-stretch
        // splitting.
        let mut inconc_by_stretch: Vec<Vec<u32>> = vec![Vec::new(); stretches.len()];
        let mut stretch_cursor = 0_usize;
        for entry in backlog {
            if entry.bounds.is_some() || replayed_already.contains_key(&entry.number) {
                continue;
            }
            while stretch_cursor < stretches.len()
                && entry.number > stretches[stretch_cursor].last_inconclusive
            {
                stretch_cursor += 1;
            }
            if stretch_cursor < stretches.len() && entry.number >= stretches[stretch_cursor].from {
                inconc_by_stretch[stretch_cursor].push(entry.number);
            }
        }
        let can_split_gaps =
            patterns_ref.len() <= 8 && format_width > 0 && !witness_groups.is_empty();
        let mut split_tasks: Vec<(usize, usize, u32, u32)> = Vec::new();
        let mut total_candidate_gaps = 0_usize;
        if can_split_gaps {
            for (s_idx, inconc) in inconc_by_stretch.iter().enumerate() {
                let mut gap_idx = 0_usize;
                for win in inconc.windows(2) {
                    if win[1].saturating_sub(win[0]) >= 200 {
                        total_candidate_gaps += 1;
                        if gap_has_long_probe_run(presence, patterns_ref, win[0], win[1], 48) {
                            split_tasks.push((s_idx, gap_idx, win[0], win[1]));
                        }
                        gap_idx += 1;
                    }
                }
            }
        }
        let potential_plans = stretches.len() + total_candidate_gaps;
        let worker_count = replay_worker_count(workers, potential_plans, total_threads);
        let two_models = self.batches_two_models();
        let per_worker_threads = (total_threads / worker_count.max(1)).max(1);
        let half_threads = (total_threads / 2).max(1);
        let half_slots =
            (worker_count >= 3 && total_threads >= 8 && half_threads > per_worker_threads)
                .then(|| HalfPoolSlots::new(shared_bands.width(), half_threads));
        let active_workers = AtomicUsize::new(worker_count);
        let rendezvous = Rendezvous::new(worker_count);
        let has_split_tasks = !split_tasks.is_empty();

        let build_stretch_plans = |verified_splits: &BTreeMap<(usize, usize), u32>,
                                   verified_mid_trials: &BTreeMap<(usize, usize), u32>,
                                   merged_presence: &BTreeMap<u32, u16>|
         -> (Vec<StretchPlan>, Vec<u32>, u64) {
            let mut plans = Vec::with_capacity(stretches.len() + verified_splits.len());
            let mut splits_made = 0_u64;
            let allow_mid_trial = !ledger_exact
                && format.width <= 1920
                && format.height <= 1080
                && format.bit_depth.bits() == 8;
            let presence_at = |k: u32| -> u16 {
                merged_presence
                    .get(&k)
                    .copied()
                    .unwrap_or_else(|| presence.get(k as usize).copied().unwrap_or(0))
            };
            for (s_idx, stretch) in stretches.iter().enumerate() {
                let inconc = &inconc_by_stretch[s_idx];
                if inconc.is_empty() {
                    continue;
                }
                let mut cur_from = stretch.from;
                let mut cur_restart = stretch.restart.clone();
                let mut cur_first_idx = 0_usize;
                let mut cur_trials = stretch.trials.clone();
                let mut gap_idx = 0_usize;
                for j in 0..inconc.len().saturating_sub(1) {
                    let n_j = inconc[j];
                    let n_next = inconc[j + 1];
                    let gap_len = n_next.saturating_sub(n_j);
                    if gap_len < 200 {
                        continue;
                    }
                    let this_gap = gap_idx;
                    gap_idx += 1;
                    if let Some(&r) = verified_splits.get(&(s_idx, this_gap)) {
                        let first_i = inconc[cur_first_idx];
                        plans.push(StretchPlan {
                            stretch_idx: s_idx,
                            from: cur_from,
                            restart: cur_restart,
                            first_inconclusive: first_i,
                            last_inconclusive: n_j,
                            inc_count: u32::try_from(j - cur_first_idx + 1).unwrap_or(u32::MAX),
                            trials: cur_trials,
                            full_first: cur_from.saturating_sub(1).max(1),
                            last: (n_j + 1).min(frames),
                        });
                        cur_from = r;
                        cur_restart = Some(Arc::clone(&split_restart));
                        cur_first_idx = j + 1;
                        cur_trials = trials_after_verified_restart(r, n_next, &split_restart);
                        splits_made += 1;
                    } else if allow_mid_trial && gap_len >= 500 {
                        let trial_from = n_next.saturating_sub(132);
                        let near_lo = trial_from.saturating_sub(16).max(cur_from);
                        let near_active = (near_lo..=trial_from)
                            .any(|k| stage_has_non_empty_bit(presence_at(k), patterns_ref));
                        if trial_from > n_j + 2
                            && trial_from > cur_from.saturating_add(132)
                            && !near_active
                        {
                            let mut mid_trials = vec![(trial_from, Arc::clone(&split_restart))];
                            let wider = n_next.saturating_sub(400);
                            if gap_len >= 700 && wider > n_j + 2 && wider > cur_from {
                                mid_trials.push((wider, Arc::clone(&split_restart)));
                            }
                            let first_i = inconc[cur_first_idx];
                            plans.push(StretchPlan {
                                stretch_idx: s_idx,
                                from: cur_from,
                                restart: cur_restart.clone(),
                                first_inconclusive: first_i,
                                last_inconclusive: n_j,
                                inc_count: u32::try_from(j - cur_first_idx + 1).unwrap_or(u32::MAX),
                                trials: cur_trials,
                                full_first: cur_from.saturating_sub(1).max(1),
                                last: (n_j + 1).min(frames),
                            });
                            cur_first_idx = j + 1;
                            cur_trials = mid_trials;
                            splits_made += 1;
                        }
                    } else if allow_mid_trial && gap_len >= 260 {
                        let clean_lo = n_next.saturating_sub(160).max(n_j + 1);
                        let any_non_empty_tail = (clean_lo..n_next)
                            .any(|k| stage_has_non_empty_bit(presence_at(k), patterns_ref));
                        let safe_trial_from = verified_mid_trials
                            .get(&(s_idx, this_gap))
                            .copied()
                            .or_else(|| {
                                (!can_split_gaps
                                    && has_proven_empty_run_ending_near(
                                        presence_at,
                                        patterns_ref,
                                        n_j + 1,
                                        n_next,
                                        160,
                                    ))
                                .then(|| n_next.saturating_sub(132))
                            });
                        if let Some(trial_from) = safe_trial_from
                            && trial_from > n_j + 2
                            && trial_from > cur_from.saturating_add(132)
                            && !any_non_empty_tail
                        {
                            let first_i = inconc[cur_first_idx];
                            plans.push(StretchPlan {
                                stretch_idx: s_idx,
                                from: cur_from,
                                restart: cur_restart.clone(),
                                first_inconclusive: first_i,
                                last_inconclusive: n_j,
                                inc_count: u32::try_from(j - cur_first_idx + 1).unwrap_or(u32::MAX),
                                trials: cur_trials,
                                full_first: cur_from.saturating_sub(1).max(1),
                                last: (n_j + 1).min(frames),
                            });
                            cur_first_idx = j + 1;
                            cur_trials = vec![(trial_from, Arc::clone(&split_restart))];
                            splits_made += 1;
                        }
                    }
                }
                let first_i = inconc[cur_first_idx];
                let last_i = *inconc.last().expect("non-empty");
                plans.push(StretchPlan {
                    stretch_idx: s_idx,
                    from: cur_from,
                    restart: cur_restart,
                    first_inconclusive: first_i,
                    last_inconclusive: last_i,
                    inc_count: u32::try_from(inconc.len().saturating_sub(cur_first_idx))
                        .unwrap_or(u32::MAX),
                    trials: cur_trials,
                    full_first: cur_from.saturating_sub(1).max(1),
                    last: (last_i + 1).min(frames),
                });
            }
            // Schedule heaviest estimated `pipe` plans first (LPT) so large active tails launch
            // at t=0 and never sit at the tail at active=1.
            let mut scored: Vec<(u32, StretchPlan)> = plans
                .into_iter()
                .map(|p| {
                    let est = estimated_pipe_frames_for_plan(
                        p.from,
                        p.full_first,
                        p.last,
                        p.inc_count,
                        if ledger_exact { &[] } else { &p.trials },
                        presence_at,
                        patterns_ref,
                    );
                    (est, p)
                })
                .collect();
            scored.sort_by_key(|(est, p)| {
                (std::cmp::Reverse(*est), p.stretch_idx, p.first_inconclusive)
            });
            let plan_scores: Vec<u32> = scored.iter().map(|(est, _)| *est).collect();
            let plans: Vec<StretchPlan> = scored.into_iter().map(|(_, p)| p).collect();
            (plans, plan_scores, splits_made)
        };
        let waits_for = |number: u32| -> bool {
            let Some(front) = backlog.front() else {
                return false;
            };
            number
                .checked_sub(front.number)
                .and_then(|offset| backlog.get(usize::try_from(offset).ok()?))
                .is_some_and(|entry| entry.number == number && entry.bounds.is_none())
        };
        let pretrial_cap: usize = if frame_px <= 2_100_000 { 32 } else { 16 };
        let record_presence = |local_presence: &mut BTreeMap<u32, u16>,
                               results: Vec<(u32, usize, bool)>| {
            for (k, i, found) in results {
                if i < 8 {
                    let base = local_presence
                        .get(&k)
                        .copied()
                        .unwrap_or_else(|| presence.get(k as usize).copied().unwrap_or(0));
                    let updated = (base & !(3 << (2 * i))) | ((1 + u16::from(found)) << (2 * i));
                    local_presence.insert(k, updated);
                }
            }
        };

        let probe_empty_gap = |reader: &mut R,
                               worker_bands: &WorkerBands<'_>,
                               worker_scratch_pool: &Mutex<Vec<ReplayBatchWorkerScratch>>,
                               stretch_from: u32,
                               trial_from: u32,
                               min_start: u32,
                               local_presence: &mut BTreeMap<u32, u16>|
         -> Option<TrialPrefix> {
            let effective_len = trial_from.saturating_sub(min_start);
            if effective_len <= 64
                || patterns_ref.len() > 8
                || format_width == 0
                || witness_groups.is_empty()
            {
                return None;
            }
            let probe_ends = dense_probe_ends(stretch_from, trial_from, min_start);
            let mut found_result = None;
            for probe_end in probe_ends {
                // Fast skip if `probe_end - 1` is already known non-empty for any active stage.
                let newest = probe_end - 1;
                let newest_bits = local_presence
                    .get(&newest)
                    .copied()
                    .unwrap_or_else(|| presence.get(newest as usize).copied().unwrap_or(0));
                if stage_has_non_empty_bit(newest_bits, patterns_ref) {
                    continue;
                }
                let mut win_starts = [u32::MAX; 8];
                let mut gap_start = probe_end;
                let mut any_stage = false;
                let mut already_non_empty = false;
                for (i, stage) in patterns_ref.iter().enumerate().take(8) {
                    if stage.detector.is_none() && stage.stand_in.is_none() {
                        continue;
                    }
                    any_stage = true;
                    let ws = timeline
                        .oldest_within(newest, stage.key.time_on_screen)
                        .saturating_sub(1)
                        .max(stretch_from);
                    win_starts[i] = ws;
                    gap_start = gap_start.min(ws);
                    if (ws..probe_end).any(|k| {
                        let bits = local_presence
                            .get(&k)
                            .copied()
                            .unwrap_or_else(|| presence.get(k as usize).copied().unwrap_or(0));
                        ((bits >> (2 * i)) & 3) == 2
                    }) {
                        already_non_empty = true;
                        break;
                    }
                }
                if !any_stage
                    || already_non_empty
                    || probe_end <= gap_start
                    || probe_end - gap_start > 48
                {
                    continue;
                }
                // 1-frame fast-reject: decode and witness ONLY `newest = probe_end - 1` first!
                // Only decode the remaining `gap_start..newest` window if `newest` is proven empty
                // across ALL active stages.
                let mut newest_need_mask = 0_u16;
                for (i, stage) in patterns_ref.iter().enumerate().take(8) {
                    if (stage.detector.is_some() || stage.stand_in.is_some())
                        && newest >= win_starts[i]
                        && (newest_bits & (3 << (2 * i))) == 0
                    {
                        newest_need_mask |= 1_u16 << i;
                    }
                }
                let aborted = AtomicBool::new(false);
                if newest_need_mask != 0 {
                    let newest_ts =
                        (newest >= 1 && newest <= frames).then(|| timeline.timestamp(newest));
                    let mut newest_frame: Option<Frame> = None;
                    let mut probe_ok = true;
                    read_stretch(
                        reader,
                        u64::from(newest - 1),
                        u64::from(newest - 1),
                        newest_ts,
                        &|_| true,
                        &mut |pos, maybe_frame| {
                            let Some(num) = pos.checked_add(1).and_then(|n| u32::try_from(n).ok())
                            else {
                                probe_ok = false;
                                return false;
                            };
                            if num != newest || num == 0 || num > frames {
                                probe_ok = false;
                                return false;
                            }
                            let Some(frame) = maybe_frame else {
                                probe_ok = false;
                                return false;
                            };
                            if frame.timestamp() != timeline.timestamp(num)
                                || frame.format() != &format
                                || !verify(pos, &frame)
                            {
                                probe_ok = false;
                                return false;
                            }
                            newest_frame = Some(frame);
                            true
                        },
                    );
                    if !probe_ok {
                        break;
                    }
                    let Some(frame) = newest_frame else {
                        break;
                    };
                    let (step_bands, _) = worker_bands.select();
                    let first_witnessed = witness_single_frame(
                        newest,
                        newest_need_mask,
                        &frame,
                        &witness_groups,
                        format_width,
                        Some(&step_bands),
                        worker_scratch_pool,
                        max_worker_pool,
                        WitnessStop::AnyStageFound(&aborted),
                    );
                    record_presence(local_presence, first_witnessed);
                    if aborted.load(Ordering::Relaxed) {
                        continue;
                    }
                }

                // `newest` is proven empty on every active stage -> witness the rest of the
                // `time_on_screen` window (`gap_start..newest`) in parallel, newest-first.
                if gap_start < newest {
                    let snapshot = local_presence.clone();
                    let need_frame = |pos: u64| -> bool {
                        let Ok(num) = u32::try_from(pos + 1) else {
                            return false;
                        };
                        if num < gap_start || num >= newest {
                            return false;
                        }
                        let bits = snapshot
                            .get(&num)
                            .copied()
                            .unwrap_or_else(|| presence.get(num as usize).copied().unwrap_or(0));
                        patterns_ref.iter().enumerate().take(8).any(|(i, stage)| {
                            (stage.detector.is_some() || stage.stand_in.is_some())
                                && num >= win_starts[i]
                                && (bits & (3 << (2 * i))) == 0
                        })
                    };
                    let any_needed = (gap_start..newest).any(|k| need_frame(u64::from(k - 1)));
                    if any_needed {
                        let first_ts = (gap_start >= 1 && gap_start <= frames)
                            .then(|| timeline.timestamp(gap_start));
                        let mut probe_frames: Vec<(u32, u16, Arc<Frame>)> = Vec::new();
                        let mut probe_verify: Vec<(u64, Arc<Frame>)> = Vec::new();
                        let mut probe_ok = true;
                        let mut expected_probe = gap_start;
                        read_stretch(
                            reader,
                            u64::from(gap_start - 1),
                            u64::from(newest - 2),
                            first_ts,
                            &need_frame,
                            &mut |pos, maybe_frame| {
                                let Some(num) =
                                    pos.checked_add(1).and_then(|n| u32::try_from(n).ok())
                                else {
                                    probe_ok = false;
                                    return false;
                                };
                                if num != expected_probe || num == 0 || num > frames {
                                    probe_ok = false;
                                    return false;
                                }
                                expected_probe += 1;
                                let Some(frame) = maybe_frame else {
                                    return true;
                                };
                                if frame.timestamp() != timeline.timestamp(num)
                                    || frame.format() != &format
                                {
                                    probe_ok = false;
                                    return false;
                                }
                                let frame_arc = Arc::new(frame);
                                probe_verify.push((pos, Arc::clone(&frame_arc)));
                                let bits = snapshot.get(&num).copied().unwrap_or_else(|| {
                                    presence.get(num as usize).copied().unwrap_or(0)
                                });
                                let mut need_mask = 0_u16;
                                for (i, stage) in patterns_ref.iter().enumerate().take(8) {
                                    if (stage.detector.is_some() || stage.stand_in.is_some())
                                        && num >= win_starts[i]
                                        && (bits & (3 << (2 * i))) == 0
                                    {
                                        need_mask |= 1_u16 << i;
                                    }
                                }
                                if need_mask != 0 {
                                    probe_frames.push((num, need_mask, frame_arc));
                                }
                                true
                            },
                        );
                        if !probe_ok || expected_probe != newest {
                            break;
                        }
                        if !probe_verify.is_empty() {
                            let (step_bands, _) = worker_bands.select();
                            let v_failed = AtomicBool::new(false);
                            step_bands.run_fine(probe_verify, |(pos, f)| {
                                if !v_failed.load(Ordering::Relaxed) && !verify(pos, &f) {
                                    v_failed.store(true, Ordering::Relaxed);
                                }
                            });
                            if v_failed.load(Ordering::Relaxed) {
                                break;
                            }
                        }
                        if !probe_frames.is_empty() {
                            probe_frames.reverse();
                            let (step_bands, _) = worker_bands.select();
                            let witnessed = witness_frames_parallel(
                                probe_frames,
                                &witness_groups,
                                format_width,
                                &step_bands,
                                worker_scratch_pool,
                                max_worker_pool,
                                WitnessStop::AnyStageFound(&aborted),
                            );
                            record_presence(local_presence, witnessed);
                        }
                    }
                }
                if let Some(found_prefix) = trial_prefix_start(
                    timeline,
                    patterns_ref,
                    presence,
                    Some(local_presence),
                    stretch_from,
                    trial_from,
                ) && (matches!(found_prefix, TrialPrefix::Exact { .. })
                    || found_prefix.start() > min_start)
                {
                    found_result = Some(found_prefix);
                    break;
                }
            }
            found_result
        };

        // Probes backward inside `(n_j + 2)..n_next` for a verified restart frame `r` satisfying
        // the EXACT same soundness invariant as `note_restart_parts`:
        //   1. Unbroken empty streak `req_start..=r` across ALL active stages with
        //      `req_start < oldest_within(r, span)` for `MOTION_WINDOW` and every stage's
        //      `time_on_screen`;
        //   2. `clears_plateau_slice` holds on frame `r` for every active `(photometry, critical)`;
        //   3. Frame `r` is NOT a luminance repeat of `r - 1` under ANY active photometry.
        // For `260..499f` gaps where no full verified restart is found, returns `VerifiedMidTrial`
        // ONLY when a clean `trial_from` anchor passed `witness_frame_for_restart` + `!repeated`,
        // zero non-empty bits exist in `(n_next - 160)..n_next`, and a downstream tail probe also
        // proved empty (guaranteeing zero-retry settlement).
        let probe_verified_restart_in_gap = |reader: &mut R,
                                             worker_bands: &Arc<Bands>,
                                             stretch_from: u32,
                                             n_j: u32,
                                             n_next: u32,
                                             local_presence: &mut BTreeMap<u32, u16>|
         -> Option<GapSplit> {
            let min_r = n_j.saturating_add(3).max(stretch_from.saturating_add(1));
            let max_r = n_next.saturating_sub(1);
            let gap_len = n_next.saturating_sub(n_j);
            if min_r > max_r
                || patterns_ref.len() > 8
                || format_width == 0
                || witness_groups.is_empty()
            {
                return None;
            }
            let max_r_bits = local_presence
                .get(&max_r)
                .copied()
                .unwrap_or_else(|| presence.get(max_r as usize).copied().unwrap_or(0));
            let candidates = mid_stretch_probe_candidates_for_gap(
                min_r,
                max_r,
                gap_len,
                all_active_stages_empty(max_r_bits, patterns_ref),
                |r| {
                    let Some(req_start) = restart_window_start(timeline, patterns_ref, r) else {
                        return false;
                    };
                    if req_start < stretch_from || r.saturating_sub(req_start) > 160 {
                        return false;
                    }
                    !(req_start..=r).any(|k| {
                        let bits = local_presence
                            .get(&k)
                            .copied()
                            .unwrap_or_else(|| presence.get(k as usize).copied().unwrap_or(0));
                        stage_has_non_empty_bit(bits, patterns_ref)
                    })
                },
            );
            let mut fallback_mid_trial: Option<u32> = None;
            for r in candidates {
                let Some(req_start) = restart_window_start(timeline, patterns_ref, r) else {
                    continue;
                };
                if req_start < stretch_from || r.saturating_sub(req_start) > 160 {
                    continue;
                }
                // Fast skip if any frame in `req_start..=r` is already known non-empty.
                if (req_start..=r).any(|k| {
                    let bits = local_presence
                        .get(&k)
                        .copied()
                        .unwrap_or_else(|| presence.get(k as usize).copied().unwrap_or(0));
                    stage_has_non_empty_bit(bits, patterns_ref)
                }) {
                    continue;
                }
                // Step 1: 1-frame fast-reject on `r` (empty map + clears_plateau_slice).
                let r_bits = local_presence
                    .get(&r)
                    .copied()
                    .unwrap_or_else(|| presence.get(r as usize).copied().unwrap_or(0));
                let mut r_need_mask = 0_u16;
                for (i, stage) in patterns_ref.iter().enumerate().take(8) {
                    if (stage.detector.is_some() || stage.stand_in.is_some())
                        && (r_bits & (3 << (2 * i))) == 0
                    {
                        r_need_mask |= 1_u16 << i;
                    }
                }
                let r_ts = (r >= 1 && r <= frames).then(|| timeline.timestamp(r));
                let mut frame_r: Option<Frame> = None;
                let mut probe_ok = true;
                read_stretch(
                    reader,
                    u64::from(r - 1),
                    u64::from(r - 1),
                    r_ts,
                    &|_| true,
                    &mut |pos, maybe_frame| {
                        let Some(num) = pos.checked_add(1).and_then(|n| u32::try_from(n).ok())
                        else {
                            probe_ok = false;
                            return false;
                        };
                        if num != r || num == 0 || num > frames {
                            probe_ok = false;
                            return false;
                        }
                        let Some(frame) = maybe_frame else {
                            probe_ok = false;
                            return false;
                        };
                        if frame.timestamp() != timeline.timestamp(num)
                            || frame.format() != &format
                            || !verify(pos, &frame)
                        {
                            probe_ok = false;
                            return false;
                        }
                        frame_r = Some(frame);
                        true
                    },
                );
                if !probe_ok {
                    return None;
                }
                let frame_r = frame_r?;
                let mut witnessed_r = Vec::new();
                let group_lums = witness_frame_for_restart(
                    r,
                    r_need_mask,
                    &frame_r,
                    &witness_groups,
                    format_width,
                    worker_bands,
                    &shared_worker_pool,
                    max_worker_pool,
                    &mut witnessed_r,
                );
                record_presence(local_presence, witnessed_r);
                let Some(group_lums) = group_lums else {
                    continue;
                };
                // Step 2: Decode `req_start..r` (always including `r - 1` for exact `!repeated`).
                let snapshot = local_presence.clone();
                let need_frame = |pos: u64| -> bool {
                    let Ok(num) = u32::try_from(pos + 1) else {
                        return false;
                    };
                    if num < req_start || num >= r {
                        return false;
                    }
                    if num + 1 == r {
                        return true;
                    }
                    let bits = snapshot
                        .get(&num)
                        .copied()
                        .unwrap_or_else(|| presence.get(num as usize).copied().unwrap_or(0));
                    patterns_ref.iter().enumerate().take(8).any(|(i, stage)| {
                        (stage.detector.is_some() || stage.stand_in.is_some())
                            && (bits & (3 << (2 * i))) == 0
                    })
                };
                let first_ts =
                    (req_start >= 1 && req_start <= frames).then(|| timeline.timestamp(req_start));
                let mut window_frames: Vec<(u32, u16, Arc<Frame>)> = Vec::new();
                let mut window_verify: Vec<(u64, Arc<Frame>)> = Vec::new();
                let mut frame_prev: Option<Arc<Frame>> = None;
                let mut win_ok = true;
                let mut expected_win = req_start;
                read_stretch(
                    reader,
                    u64::from(req_start - 1),
                    u64::from(r - 2),
                    first_ts,
                    &need_frame,
                    &mut |pos, maybe_frame| {
                        let Some(num) = pos.checked_add(1).and_then(|n| u32::try_from(n).ok())
                        else {
                            win_ok = false;
                            return false;
                        };
                        if num != expected_win || num == 0 || num > frames {
                            win_ok = false;
                            return false;
                        }
                        expected_win += 1;
                        let Some(frame) = maybe_frame else {
                            return true;
                        };
                        if frame.timestamp() != timeline.timestamp(num) || frame.format() != &format
                        {
                            win_ok = false;
                            return false;
                        }
                        let frame_arc = Arc::new(frame);
                        window_verify.push((pos, Arc::clone(&frame_arc)));
                        if num + 1 == r {
                            frame_prev = Some(Arc::clone(&frame_arc));
                        }
                        let bits = snapshot
                            .get(&num)
                            .copied()
                            .unwrap_or_else(|| presence.get(num as usize).copied().unwrap_or(0));
                        let mut need_mask = 0_u16;
                        for (i, stage) in patterns_ref.iter().enumerate().take(8) {
                            if (stage.detector.is_some() || stage.stand_in.is_some())
                                && (bits & (3 << (2 * i))) == 0
                            {
                                need_mask |= 1_u16 << i;
                            }
                        }
                        if need_mask != 0 {
                            window_frames.push((num, need_mask, frame_arc));
                        }
                        true
                    },
                );
                if !win_ok || expected_win != r {
                    return None;
                }
                if !window_verify.is_empty() {
                    let v_failed = AtomicBool::new(false);
                    worker_bands.run_fine(window_verify, |(pos, f)| {
                        if !v_failed.load(Ordering::Relaxed) && !verify(pos, &f) {
                            v_failed.store(true, Ordering::Relaxed);
                        }
                    });
                    if v_failed.load(Ordering::Relaxed) {
                        return None;
                    }
                }
                let frame_prev = frame_prev?;
                // Step 3: Exact `!repeated` check against `r - 1` across ALL active photometries.
                if frame_matches_any_group_luminance(
                    &frame_prev,
                    &group_lums,
                    &witness_groups,
                    &shared_worker_pool,
                    max_worker_pool,
                ) {
                    continue;
                }
                if (260..500).contains(&gap_len)
                    && r <= n_next.saturating_sub(120)
                    && r >= n_next.saturating_sub(160)
                    && r > n_j + 2
                    && r > stretch_from.saturating_add(132)
                {
                    fallback_mid_trial.get_or_insert(r);
                }
                // Step 4: Parallel newest-first witness of all uncached frames in `req_start..r`.
                let aborted = AtomicBool::new(false);
                if !window_frames.is_empty() {
                    window_frames.reverse();
                    let witnessed = witness_frames_parallel(
                        window_frames,
                        &witness_groups,
                        format_width,
                        worker_bands,
                        &shared_worker_pool,
                        max_worker_pool,
                        WitnessStop::AnyStageFound(&aborted),
                    );
                    record_presence(local_presence, witnessed);
                }
                if aborted.load(Ordering::Relaxed) {
                    continue;
                }
                // Final soundness check: every frame in `req_start..=r` is proven empty on ALL
                // active stages.
                let all_empty = (req_start..=r).all(|k| {
                    let bits = local_presence
                        .get(&k)
                        .copied()
                        .unwrap_or_else(|| presence.get(k as usize).copied().unwrap_or(0));
                    all_active_stages_empty(bits, patterns_ref)
                });
                if all_empty {
                    return Some(GapSplit::VerifiedRestart(r));
                }
            }
            if (260..500).contains(&gap_len)
                && let Some(tf) = fallback_mid_trial
            {
                let clean_lo = n_next.saturating_sub(160).max(n_j + 1);
                let any_non_empty_tail = (clean_lo..n_next).any(|k| {
                    let bits = local_presence
                        .get(&k)
                        .copied()
                        .unwrap_or_else(|| presence.get(k as usize).copied().unwrap_or(0));
                    stage_has_non_empty_bit(bits, patterns_ref)
                });
                let tail_check_lo = tf.saturating_add(32);
                let tail_check_hi = n_next.saturating_sub(16);
                let tail_has_proven_empty = tail_check_lo < tail_check_hi
                    && (tail_check_lo..tail_check_hi).any(|k| {
                        let bits = local_presence
                            .get(&k)
                            .copied()
                            .unwrap_or_else(|| presence.get(k as usize).copied().unwrap_or(0));
                        all_active_stages_empty(bits, patterns_ref)
                    });
                if !any_non_empty_tail && tail_has_proven_empty {
                    return Some(GapSplit::VerifiedMidTrial(tf));
                }
            }
            None
        };

        // Checks whether a single frame `k` is non-empty for any active stage (using cached
        // presence first, falling back to a 1-frame decode + witness). Used by Smart Trial
        // Selection to detect active patterns spanning `trial.0 .. deadline`.
        let witness_check_frame_non_empty = |reader: &mut R,
                                             worker_bands: &WorkerBands<'_>,
                                             worker_scratch_pool: &Mutex<
            Vec<ReplayBatchWorkerScratch>,
        >,
                                             k: u32,
                                             local_presence: &mut BTreeMap<u32, u16>|
         -> bool {
            if k == 0
                || k > frames
                || patterns_ref.len() > 8
                || format_width == 0
                || witness_groups.is_empty()
            {
                return false;
            }
            let bits = local_presence
                .get(&k)
                .copied()
                .unwrap_or_else(|| presence.get(k as usize).copied().unwrap_or(0));
            if stage_has_non_empty_bit(bits, patterns_ref) {
                return true;
            }
            let mut need_mask = 0_u16;
            for (i, stage) in patterns_ref.iter().enumerate().take(8) {
                if (stage.detector.is_some() || stage.stand_in.is_some())
                    && (bits & (3 << (2 * i))) == 0
                {
                    need_mask |= 1_u16 << i;
                }
            }
            if need_mask == 0 {
                return false;
            }
            let k_ts = Some(timeline.timestamp(k));
            let mut decoded: Option<Frame> = None;
            let mut ok = true;
            read_stretch(
                reader,
                u64::from(k - 1),
                u64::from(k - 1),
                k_ts,
                &|_| true,
                &mut |pos, maybe_frame| {
                    let Some(num) = pos.checked_add(1).and_then(|n| u32::try_from(n).ok()) else {
                        ok = false;
                        return false;
                    };
                    if num != k || num == 0 || num > frames {
                        ok = false;
                        return false;
                    }
                    let Some(frame) = maybe_frame else {
                        ok = false;
                        return false;
                    };
                    if frame.timestamp() != timeline.timestamp(num)
                        || frame.format() != &format
                        || !verify(pos, &frame)
                    {
                        ok = false;
                        return false;
                    }
                    decoded = Some(frame);
                    true
                },
            );
            if ok && let Some(frame) = decoded {
                let aborted = AtomicBool::new(false);
                let (step_bands, _) = worker_bands.select();
                let res = witness_single_frame(
                    k,
                    need_mask,
                    &frame,
                    &witness_groups,
                    format_width,
                    Some(&step_bands),
                    worker_scratch_pool,
                    max_worker_pool,
                    WitnessStop::AnyStageFound(&aborted),
                );
                record_presence(local_presence, res);
                aborted.load(Ordering::Relaxed)
            } else {
                false
            }
        };

        let run_attempt = |reader: &mut R,
                           worker_bands: &WorkerBands<'_>,
                           plan: &StretchPlan,
                           trial: Option<&(u32, Arc<Restart>)>,
                           safe_froms: Option<&[u32]>,
                           first: u32,
                           last: u32,
                           local_presence: &mut BTreeMap<u32, u16>,
                           reuse: &mut WorkerReuse|
         -> Attempt {
            let plan_waits_for = |number: u32| -> bool {
                number >= plan.first_inconclusive
                    && number <= plan.last_inconclusive
                    && waits_for(number)
            };
            let waits_frames: Vec<u32> = (plan.first_inconclusive..=plan.last_inconclusive)
                .filter(|&n| waits_for(n))
                .collect();
            for allow_still_skip in [true, false] {
                let recycled = reuse.recycled.take();
                let (initial_bands, _) = worker_bands.select();
                let Some(mut fresh) = fresh_pattern_pass_at(
                    rule_sets,
                    viewing_condition,
                    format,
                    timeline,
                    plan.from,
                    plan.restart.as_ref(),
                    trial,
                    initial_bands,
                ) else {
                    return Attempt::Done(StretchOutcome {
                        replayed: Vec::new(),
                        measured_end: None,
                        failed: true,
                    });
                };
                let active_tos: Vec<crate::rule_set::Interval> = fresh
                    .patterns
                    .iter()
                    .filter(|s| s.detector.is_some())
                    .map(|s| s.key.time_on_screen)
                    .collect();
                let still_mode_for = |num: u32, current: bool| -> u8 {
                    if current {
                        return crate::pattern::PatternDetector::STILL_FULL;
                    }
                    let idx = waits_frames.partition_point(|&c| c <= num);
                    let Some(&next_cur) = waits_frames.get(idx) else {
                        let base = if allow_still_skip {
                            crate::pattern::PatternDetector::STILL_SKIP_ALL
                        } else {
                            crate::pattern::PatternDetector::STILL_FULL
                        };
                        return base | crate::pattern::PatternDetector::MOTION_SKIP_COUNTERS;
                    };
                    let turn_start =
                        timeline.oldest_within(next_cur, crate::pattern::MOTION_LOOKBACK);
                    let motion_flag = if num < turn_start {
                        crate::pattern::PatternDetector::MOTION_SKIP_COUNTERS
                    } else {
                        0
                    };
                    if !allow_still_skip {
                        return crate::pattern::PatternDetector::STILL_FULL | motion_flag;
                    }
                    let k0 = turn_start.saturating_sub(1);
                    if num >= k0 {
                        return crate::pattern::PatternDetector::STILL_FULL | motion_flag;
                    }
                    let hold_warmup = active_tos
                        .iter()
                        .map(|&tos| timeline.oldest_within(k0, tos).saturating_sub(1))
                        .min()
                        .unwrap_or(k0);
                    let base = if num < hold_warmup {
                        crate::pattern::PatternDetector::STILL_SKIP_ALL
                    } else {
                        crate::pattern::PatternDetector::STILL_HOLD_ONLY
                    };
                    base | motion_flag
                };
                fresh.map_pool = Arc::clone(&shared_map_pool);
                for stage in &mut fresh.patterns {
                    if let Some(det) = stage.detector.as_mut() {
                        det.set_bound_map_pool(Arc::clone(&fresh.map_pool));
                    }
                }
                // Transfer warm scratch buffers extracted from the previous stretch/attempt on this
                // worker thread to avoid OS mmap/munmap churn while keeping algorithmic state fresh.
                if let Some(RecycledReplayScratch {
                    scratches,
                    pattern_staging,
                }) = recycled
                {
                    for (src_scratch, dst_s) in scratches.into_iter().zip(&mut fresh.patterns) {
                        if let (Some(scratch), Some(dst)) = (src_scratch, dst_s.detector.as_mut()) {
                            dst.put_replay_scratch(scratch);
                        }
                    }
                    fresh.pattern_staging = pattern_staging;
                }
                if trial.is_some()
                    && first > plan.from
                    && let Some(sfroms) = safe_froms
                {
                    for (i, stage) in fresh.patterns.iter_mut().enumerate() {
                        if let Some(d) = &mut stage.detector {
                            let sfrom = sfroms.get(i).copied().unwrap_or(plan.from);
                            let photo = &fresh.photometries[stage.key.photometry];
                            for n in sfrom..first {
                                let bits = local_presence.get(&n).copied().unwrap_or_else(|| {
                                    presence.get(n as usize).copied().unwrap_or(0)
                                });
                                let code = if i < 8 { (bits >> (2 * i)) & 3 } else { 0 };
                                let mapped = code == 2;
                                d.advance_reference(
                                    n,
                                    Ok(mapped),
                                    timeline,
                                    &fresh.bands,
                                    &mut fresh.pattern_staging,
                                    &photo.photometer,
                                );
                            }
                        }
                    }
                }
                let first_entry_due = trial.is_some().then(|| {
                    (
                        plan.first_inconclusive,
                        crate::pattern::PatternDetector::history_due(
                            plan.first_inconclusive,
                            timeline,
                        ),
                    )
                });
                let trial_from = trial.map(|(f, _)| *f);
                let local_snapshot = local_presence.clone();
                let need_frame = |pos: u64| -> bool {
                    let Some(tfrom) = trial_from else {
                        return true;
                    };
                    let Ok(num) = u32::try_from(pos + 1) else {
                        return true;
                    };
                    if num + 1 >= tfrom || num < plan.from || patterns_ref.len() > 8 {
                        return true;
                    }
                    let bits = local_snapshot
                        .get(&num)
                        .copied()
                        .unwrap_or_else(|| presence.get(num as usize).copied().unwrap_or(0));
                    for i in 0..patterns_ref.len() {
                        if active_stage_mask & (3 << (2 * i)) != 0 {
                            if safe_froms
                                .is_some_and(|sf| num < sf.get(i).copied().unwrap_or(plan.from))
                            {
                                continue;
                            }
                            let code = (bits >> (2 * i)) & 3;
                            if code != 1 && code != 2 {
                                return true;
                            }
                        }
                    }
                    false
                };
                let mut expected = first;
                let mut kept = Vec::new();
                let mut replayed = Vec::new();
                let mut measured_end = None;
                let mut needs_retry = false;
                let mut still_skip_retry = false;
                let mut failed = false;
                let can_batch = fresh.can_batch_pattern_replay();
                let batch_cap = if can_batch { REPLAY_BATCH_FRAMES } else { 1 };
                let min_batch_measure = trial_from.map_or(plan.from, |tf| plan.from.max(tf));
                let mut pending_batch: Vec<(u32, Frame, u16)> = Vec::new();
                let mut ahead: VecDeque<BatchAhead> = VecDeque::new();
                let mut pending_pretrial: Vec<(u32, Option<Arc<Frame>>, u16)> = Vec::new();
                let mut still_tracker = capture.map(|cap| {
                    ReplayStillTracker::new(&pattern_rule_specs, gate, timeline, frame_px, cap)
                });
                let worker_scratch_pool = &shared_worker_pool;

                let flush_pretrial =
                    |pending_pretrial: &mut Vec<(u32, Option<Arc<Frame>>, u16)>,
                     fresh: &mut Analyzer,
                     local_presence: &mut BTreeMap<u32, u16>,
                     failed: &mut bool|
                     -> bool {
                        if pending_pretrial.is_empty() {
                            return true;
                        }
                        let to_verify: Vec<(u64, Arc<Frame>)> = pending_pretrial
                            .iter()
                            .filter_map(|(num, maybe_pic, _)| {
                                maybe_pic
                                    .as_ref()
                                    .map(|pic| (u64::from(*num - 1), Arc::clone(pic)))
                            })
                            .collect();
                        if !to_verify.is_empty() {
                            let (step_bands, _) = worker_bands.select();
                            let v_failed = AtomicBool::new(false);
                            step_bands.run_fine(to_verify, |(pos, f)| {
                                if !v_failed.load(Ordering::Relaxed) && !verify(pos, &f) {
                                    v_failed.store(true, Ordering::Relaxed);
                                }
                            });
                            if v_failed.load(Ordering::Relaxed) {
                                pending_pretrial.clear();
                                *failed = true;
                                return false;
                            }
                        }
                        let stage_count = fresh.patterns.len();
                        let skip_stage_at = |i: usize, num: u32| -> bool {
                            trial_from.is_some_and(|tf| num + 1 < tf)
                                && safe_froms
                                    .is_some_and(|sf| num < sf.get(i).copied().unwrap_or(plan.from))
                        };
                        // Pre-witness deterministic forward stride frames in parallel across `worker_bands`
                        // using fused dual-photo YCbCr->RGB + `lum_q` `rm_q` fast filtering.
                        if stage_count <= 16 && format_width > 0 && !witness_groups.is_empty() {
                            let mut sim_latest = [0_u32; 16];
                            let mut sim_failed = [true; 16];
                            for (i, stage) in fresh.patterns.iter().enumerate() {
                                if let Some((latest, is_failed)) = stage
                                    .detector
                                    .as_ref()
                                    .and_then(crate::pattern::PatternDetector::trial_stride_state)
                                {
                                    sim_latest[i] = latest;
                                    sim_failed[i] = is_failed;
                                }
                            }
                            let mut stride_frames: Vec<(u32, u16, Arc<Frame>)> = Vec::new();
                            for (num, maybe_pic, bits) in pending_pretrial.iter() {
                                let cur_bits = local_presence.get(num).copied().unwrap_or(*bits);
                                let mut need_mask = 0_u16;
                                for (i, stage) in fresh.patterns.iter().enumerate() {
                                    if sim_failed[i] || skip_stage_at(i, *num) {
                                        continue;
                                    }
                                    let code = if i < 8 { (cur_bits >> (2 * i)) & 3 } else { 0 };
                                    if code == 2 {
                                        sim_latest[i] = *num;
                                        continue;
                                    }
                                    let gap =
                                        timeline.oldest_within(*num, stage.key.time_on_screen);
                                    let held = sim_latest[i] != 0 && sim_latest[i] + 1 >= gap;
                                    if !held {
                                        if code == 0 {
                                            need_mask |= 1_u16 << i;
                                        }
                                        sim_latest[i] = *num;
                                    }
                                }
                                if need_mask != 0
                                    && let Some(pic) = maybe_pic.as_ref()
                                {
                                    stride_frames.push((*num, need_mask, Arc::clone(pic)));
                                }
                            }
                            if !stride_frames.is_empty() {
                                let (step_bands, _) = worker_bands.select();
                                let witnessed = witness_frames_parallel(
                                    stride_frames,
                                    &witness_groups,
                                    format_width,
                                    &step_bands,
                                    worker_scratch_pool,
                                    max_worker_pool,
                                    WitnessStop::None,
                                );
                                record_presence(local_presence, witnessed);
                            }
                        }

                        // Advance every detector in exact frame order. Whenever any stage needs an
                        // uncached witness at `idx`, coalesce BOTH backward `trial.recent` windows (with
                        // per-(window, stage) newest-first early-stop) AND confirmed empty-run forward
                        // frames across the remaining `pending_pretrial[idx..]` into a single parallel
                        // `witness_frames_parallel_windowed` barrier.
                        for idx in 0..pending_pretrial.len() {
                            let (num, ref maybe_pic, bits) = pending_pretrial[idx];
                            if stage_count <= 8 && format_width > 0 && !witness_groups.is_empty() {
                                let cur_bits = local_presence.get(&num).copied().unwrap_or(bits);
                                let mut any_uncached_at_idx = false;
                                for (i, stage) in fresh.patterns.iter().enumerate() {
                                    if skip_stage_at(i, num) {
                                        continue;
                                    }
                                    let Some(d) = stage.detector.as_ref() else {
                                        continue;
                                    };
                                    let Some((latest, is_failed)) = d.trial_stride_state() else {
                                        continue;
                                    };
                                    if is_failed {
                                        continue;
                                    }
                                    let code = (cur_bits >> (2 * i)) & 3;
                                    if code == 2 {
                                        continue;
                                    }
                                    let gap = timeline.oldest_within(num, stage.key.time_on_screen);
                                    let held = latest != 0 && latest + 1 >= gap;
                                    let is_trial_end = trial_from.is_some_and(|tf| num + 1 == tf);
                                    if !held || is_trial_end {
                                        if code == 0 && maybe_pic.is_some() {
                                            any_uncached_at_idx = true;
                                            break;
                                        }
                                        if let Some(needed) =
                                            d.trial_recent_needed_for(num, false, timeline)
                                        {
                                            for (k, _) in needed {
                                                let k_bits = local_presence
                                                    .get(&k)
                                                    .copied()
                                                    .unwrap_or_else(|| {
                                                        presence
                                                            .get(k as usize)
                                                            .copied()
                                                            .unwrap_or(0)
                                                    });
                                                let k_code = (k_bits >> (2 * i)) & 3;
                                                if k_code == 2 {
                                                    break;
                                                }
                                                if k_code == 0 {
                                                    any_uncached_at_idx = true;
                                                    break;
                                                }
                                            }
                                            if any_uncached_at_idx {
                                                break;
                                            }
                                        }
                                    }
                                }

                                if any_uncached_at_idx {
                                    let mut coalesced: BTreeMap<u32, CoalescedFrame> =
                                        BTreeMap::new();
                                    let mut max_windows = 0_usize;
                                    let add_frame =
                                        |map: &mut BTreeMap<u32, CoalescedFrame>,
                                         k: u32,
                                         stage_i: usize,
                                         slot: u8,
                                         rank: u32,
                                         wf: Arc<Frame>| {
                                            map.entry(k)
                                                .and_modify(|entry| {
                                                    entry.mask |= 1_u16 << stage_i;
                                                    entry.slots[stage_i] = slot;
                                                    if rank < entry.rank {
                                                        entry.rank = rank;
                                                    }
                                                })
                                                .or_insert_with(|| {
                                                    let mut slots = [u8::MAX; 8];
                                                    slots[stage_i] = slot;
                                                    CoalescedFrame {
                                                        mask: 1_u16 << stage_i,
                                                        slots,
                                                        rank,
                                                        frame: wf,
                                                    }
                                                });
                                        };

                                    for (i, stage) in fresh.patterns.iter().enumerate() {
                                        let Some(d) = stage.detector.as_ref() else {
                                            continue;
                                        };
                                        let Some((mut sim_latest, is_failed)) =
                                            d.trial_stride_state()
                                        else {
                                            continue;
                                        };
                                        if is_failed {
                                            continue;
                                        }
                                        let mut carryover_alive = true;
                                        let mut skip_until_true = false;
                                        let mut stage_windows = 0_usize;
                                        let mut sim_recent: VecDeque<(u32, Arc<Frame>)> =
                                            VecDeque::new();
                                        for &(n_j, ref pic_j, bits_j) in &pending_pretrial[idx..] {
                                            if skip_stage_at(i, n_j) {
                                                continue;
                                            }
                                            let j_bits =
                                                local_presence.get(&n_j).copied().unwrap_or(bits_j);
                                            let j_code = (j_bits >> (2 * i)) & 3;
                                            if j_code == 2 {
                                                sim_latest = n_j;
                                                sim_recent.clear();
                                                carryover_alive = false;
                                                skip_until_true = false;
                                                continue;
                                            }
                                            if skip_until_true {
                                                continue;
                                            }
                                            let gap_j = timeline
                                                .oldest_within(n_j, stage.key.time_on_screen);
                                            if j_code == 0
                                                && let Some(p) = pic_j.as_ref()
                                            {
                                                sim_recent.push_back((n_j, Arc::clone(p)));
                                            }
                                            while sim_recent
                                                .front()
                                                .is_some_and(|(k, _)| *k + 1 < gap_j)
                                            {
                                                sim_recent.pop_front();
                                            }
                                            if sim_recent.len() > 32 {
                                                break;
                                            }
                                            let is_trial_end =
                                                trial_from.is_some_and(|tf| n_j + 1 == tf);
                                            let held = sim_latest != 0 && sim_latest + 1 >= gap_j;
                                            if !held || is_trial_end {
                                                if sim_latest != 0 {
                                                    let slot = u8::try_from(stage_windows)
                                                        .ok()
                                                        .filter(|&s| s < u8::MAX);
                                                    let slot_u8 = slot.unwrap_or(u8::MAX);
                                                    let mut added_any = false;
                                                    let mut hit_known_true = false;
                                                    for (k, wf) in sim_recent.iter().rev() {
                                                        if *k + 1 < gap_j {
                                                            break;
                                                        }
                                                        let k_bits = local_presence
                                                            .get(k)
                                                            .copied()
                                                            .unwrap_or_else(|| {
                                                                presence
                                                                    .get(*k as usize)
                                                                    .copied()
                                                                    .unwrap_or(0)
                                                            });
                                                        let k_code = (k_bits >> (2 * i)) & 3;
                                                        if k_code == 2 {
                                                            hit_known_true = true;
                                                            break;
                                                        }
                                                        if k_code == 0 {
                                                            add_frame(
                                                                &mut coalesced,
                                                                *k,
                                                                i,
                                                                slot_u8,
                                                                n_j.saturating_sub(*k),
                                                                Arc::clone(wf),
                                                            );
                                                            added_any = true;
                                                        }
                                                    }
                                                    if !hit_known_true
                                                        && carryover_alive
                                                        && let Some(needed) = d
                                                            .trial_recent_needed_for(
                                                                n_j, false, timeline,
                                                            )
                                                    {
                                                        for (k, wf) in needed {
                                                            let k_bits = local_presence
                                                                .get(&k)
                                                                .copied()
                                                                .unwrap_or_else(|| {
                                                                    presence
                                                                        .get(k as usize)
                                                                        .copied()
                                                                        .unwrap_or(0)
                                                                });
                                                            let k_code = (k_bits >> (2 * i)) & 3;
                                                            if k_code == 2 {
                                                                break;
                                                            }
                                                            if k_code == 0 {
                                                                add_frame(
                                                                    &mut coalesced,
                                                                    k,
                                                                    i,
                                                                    slot_u8,
                                                                    n_j.saturating_sub(k),
                                                                    wf,
                                                                );
                                                                added_any = true;
                                                            }
                                                        }
                                                    }
                                                    if added_any && slot.is_some() {
                                                        stage_windows += 1;
                                                    }
                                                    sim_recent.clear();
                                                    carryover_alive = false;
                                                    sim_latest = 0;
                                                    skip_until_true = true;
                                                } else {
                                                    for (k, wf) in sim_recent.drain(..).rev() {
                                                        if k + 1 < gap_j {
                                                            break;
                                                        }
                                                        let k_bits = local_presence
                                                            .get(&k)
                                                            .copied()
                                                            .unwrap_or_else(|| {
                                                                presence
                                                                    .get(k as usize)
                                                                    .copied()
                                                                    .unwrap_or(0)
                                                            });
                                                        if (k_bits & (3 << (2 * i))) == 0 {
                                                            add_frame(
                                                                &mut coalesced,
                                                                k,
                                                                i,
                                                                u8::MAX,
                                                                u32::MAX,
                                                                wf,
                                                            );
                                                        }
                                                    }
                                                    if carryover_alive
                                                        && let Some(needed) = d
                                                            .trial_recent_needed_for(
                                                                n_j, false, timeline,
                                                            )
                                                    {
                                                        for (k, wf) in needed {
                                                            let k_bits = local_presence
                                                                .get(&k)
                                                                .copied()
                                                                .unwrap_or_else(|| {
                                                                    presence
                                                                        .get(k as usize)
                                                                        .copied()
                                                                        .unwrap_or(0)
                                                                });
                                                            if (k_bits & (3 << (2 * i))) == 0 {
                                                                add_frame(
                                                                    &mut coalesced,
                                                                    k,
                                                                    i,
                                                                    u8::MAX,
                                                                    u32::MAX,
                                                                    wf,
                                                                );
                                                            }
                                                        }
                                                    }
                                                    carryover_alive = false;
                                                }
                                            }
                                        }
                                        max_windows = max_windows.max(stage_windows);
                                    }

                                    if !coalesced.is_empty() {
                                        let mut ranked: Vec<(u32, CoalescedFrame)> =
                                            coalesced.into_iter().collect();
                                        ranked.sort_unstable_by_key(|(k, entry)| {
                                            (entry.rank, std::cmp::Reverse(*k))
                                        });
                                        let batch_vec: Vec<(u32, u16, [u8; 8], Arc<Frame>)> =
                                            ranked
                                                .into_iter()
                                                .map(|(k, entry)| {
                                                    (k, entry.mask, entry.slots, entry.frame)
                                                })
                                                .collect();
                                        let max_found: Vec<[AtomicU32; 16]> = (0..max_windows)
                                            .map(|_| std::array::from_fn(|_| AtomicU32::new(0)))
                                            .collect();
                                        let (step_bands, _) = worker_bands.select();
                                        let witnessed = witness_frames_parallel_windowed(
                                            batch_vec,
                                            &witness_groups,
                                            format_width,
                                            &step_bands,
                                            worker_scratch_pool,
                                            max_worker_pool,
                                            &max_found,
                                        );
                                        record_presence(local_presence, witnessed);
                                    }
                                }
                            }

                            for (i, stage) in fresh.patterns.iter_mut().enumerate() {
                                if skip_stage_at(i, num) {
                                    continue;
                                }
                                let Some(d) = stage.detector.as_mut() else {
                                    continue;
                                };
                                let cur_bits = local_presence.get(&num).copied().unwrap_or(bits);
                                let code = if i < 8 { (cur_bits >> (2 * i)) & 3 } else { 0 };
                                let pres =
                                    match code {
                                        1 => Ok(false),
                                        2 => Ok(true),
                                        _ => Err(Arc::clone(maybe_pic.as_ref().expect(
                                            "unknown-presence pre-trial frame was decoded",
                                        ))),
                                    };
                                d.advance_reference_with_witness(
                                    num,
                                    pres,
                                    timeline,
                                    &mut |k, wf| {
                                        if i < 8 {
                                            let k_bits = local_presence
                                                .get(&k)
                                                .copied()
                                                .unwrap_or_else(|| {
                                                    presence.get(k as usize).copied().unwrap_or(0)
                                                });
                                            let k_code = (k_bits >> (2 * i)) & 3;
                                            if k_code == 1 {
                                                return false;
                                            }
                                            if k_code == 2 {
                                                return true;
                                            }
                                        }
                                        let mask = if i < 16 { 1_u16 << i } else { 0 };
                                        let (step_bands, _) = worker_bands.select();
                                        let witnessed = witness_single_frame(
                                            k,
                                            mask,
                                            wf,
                                            &witness_groups,
                                            format_width,
                                            Some(&step_bands),
                                            worker_scratch_pool,
                                            max_worker_pool,
                                            WitnessStop::None,
                                        );
                                        let found = witnessed
                                            .iter()
                                            .find(|&&(wk, wi, _)| wk == k && wi == i)
                                            .is_some_and(|&(_, _, f)| f);
                                        record_presence(local_presence, witnessed);
                                        found
                                    },
                                );
                            }
                        }
                        pending_pretrial.clear();
                        true
                    };

                let consume_ready = |pre: super::PrecomputedReplayBatch,
                                     step_bands: &Bands,
                                     fresh: &mut Analyzer,
                                     kept: &mut Vec<Replayed>,
                                     replayed: &mut Vec<(u32, Replayed)>,
                                     still_tracker: &mut Option<ReplayStillTracker<'_>>,
                                     measured_end: &mut Option<i128>,
                                     needs_retry: &mut bool,
                                     still_skip_retry: &mut bool,
                                     failed: &mut bool,
                                     spare_cap: usize|
                 -> bool {
                    let res = fresh.consume_precomputed_replay_batch(
                        pre,
                        kept,
                        Some(step_bands),
                        Some(spare_cap),
                        |analyzer, kept, _idx, num| {
                            if let Some((requested, deadline)) = first_entry_due
                                && (num + 1 == deadline || num == requested)
                            {
                                let valid = analyzer
                                    .patterns
                                    .iter()
                                    .filter_map(|s| s.detector.as_ref())
                                    .all(|d| d.history_settled_before(deadline));
                                if !valid {
                                    *needs_retry = true;
                                    return Ok(BatchFrameAction::Stop);
                                }
                            }
                            if allow_still_skip
                                && analyzer
                                    .patterns
                                    .iter()
                                    .filter_map(|s| s.detector.as_ref())
                                    .any(crate::pattern::PatternDetector::stillness_skip_ambiguous)
                            {
                                *still_skip_retry = true;
                                return Ok(BatchFrameAction::Stop);
                            }
                            if num == last && num == frames {
                                analyzer.end_patterns(ledger_stated, kept)?;
                                *measured_end =
                                    analyzer.timeline.as_ref().map(Timeline::end_of_newest);
                            }
                            for item in std::mem::take(kept) {
                                if let Some(measured) = item.number()
                                    && plan_waits_for(measured)
                                {
                                    if let Some(tracker) = still_tracker.as_mut() {
                                        tracker.observe(measured, &item);
                                    }
                                    replayed.push((measured, item));
                                }
                            }
                            Ok(BatchFrameAction::Continue)
                        },
                    );
                    if res.is_err() {
                        *failed = true;
                        return false;
                    }
                    !*needs_retry && !*still_skip_retry
                };

                let flush_pending = |pending_batch: &mut Vec<(u32, Frame, u16)>,
                                     ahead: &mut VecDeque<BatchAhead>,
                                     start: &StartBatch<'_>,
                                     is_last_batch: bool,
                                     fresh: &mut Analyzer,
                                     kept: &mut Vec<Replayed>,
                                     replayed: &mut Vec<(u32, Replayed)>,
                                     still_tracker: &mut Option<ReplayStillTracker<'_>>,
                                     measured_end: &mut Option<i128>,
                                     needs_retry: &mut bool,
                                     still_skip_retry: &mut bool,
                                     failed: &mut bool|
                 -> bool {
                    let (step_bands_arc, active) = worker_bands.select();
                    let step_bands = step_bands_arc.as_ref();
                    let allow_dual_split =
                        active <= 2 || step_bands.thread_count() >= THREADS_FOR_TWO_MODELS;
                    let can_pipeline = can_batch && step_bands.thread_count() >= 4;
                    let spare_cap = batch_cap;
                    let models = if two_models { 2 } else { 1 };
                    let at_once = batches_at_once(active, step_bands.thread_count(), models);
                    let batch_has_deadline = first_entry_due.is_some_and(|(req, dl)| {
                        pending_batch
                            .iter()
                            .any(|&(num, _, _)| num + 1 == dl || num == req)
                    });
                    let take_over_all = is_last_batch || !can_pipeline || batch_has_deadline;
                    if ahead.is_empty() && pending_batch.len() == 1 && take_over_all {
                        let (num, frame, bits) = pending_batch.pop().expect("len == 1");
                        if !verify(u64::from(num - 1), &frame) {
                            *failed = true;
                            return false;
                        }
                        let needs_area = plan_waits_for(num - 1);
                        let current = plan_waits_for(num);
                        let still_mode = still_mode_for(num, current);
                        for (i, stage) in fresh.patterns.iter_mut().enumerate() {
                            if let Some(detector) = stage.detector.as_mut() {
                                detector.history_only = !current;
                                detector.known_empty_map =
                                    !current && i < 8 && ((bits >> (2 * i)) & 3) == 1;
                                detector.set_still_skip_mode(still_mode);
                                if !needs_area {
                                    detector.skip_area();
                                }
                            }
                        }
                        if fresh.analyse_patterns(&frame, Some(kept)).is_err() {
                            *failed = true;
                            return false;
                        }
                        if let Some((requested, deadline)) = first_entry_due
                            && (num + 1 == deadline || num == requested)
                        {
                            let valid = fresh
                                .patterns
                                .iter()
                                .filter_map(|s| s.detector.as_ref())
                                .all(|d| d.history_settled_before(deadline));
                            if !valid {
                                *needs_retry = true;
                                return false;
                            }
                        }
                        if allow_still_skip
                            && fresh
                                .patterns
                                .iter()
                                .filter_map(|s| s.detector.as_ref())
                                .any(crate::pattern::PatternDetector::stillness_skip_ambiguous)
                        {
                            *still_skip_retry = true;
                            return false;
                        }
                        if num == last && num == frames {
                            if fresh.end_patterns(ledger_stated, kept).is_err() {
                                *failed = true;
                                return false;
                            }
                            *measured_end = fresh.timeline.as_ref().map(Timeline::end_of_newest);
                        }
                        if let Some(tracker) = still_tracker.as_mut()
                            && plan_waits_for(num)
                        {
                            tracker.note_frame(num, Arc::new(frame));
                        }
                        for item in std::mem::take(kept) {
                            if let Some(measured) = item.number()
                                && plan_waits_for(measured)
                            {
                                if let Some(tracker) = still_tracker.as_mut() {
                                    tracker.observe(measured, &item);
                                }
                                replayed.push((measured, item));
                            }
                        }
                        return true;
                    }
                    let mut new = None;
                    if !pending_batch.is_empty() {
                        let mut retained = Vec::new();
                        let entries: Vec<super::ReplayBatchEntry<'static>> = pending_batch
                            .drain(..)
                            .map(|(num, frame, bits)| {
                                let current = plan_waits_for(num);
                                let frame = if still_tracker.is_some() && current {
                                    let frame = Arc::new(frame);
                                    retained.push((num, Arc::clone(&frame)));
                                    super::BatchFrame::Shared(frame)
                                } else {
                                    super::BatchFrame::Owned(frame)
                                };
                                super::ReplayBatchEntry {
                                    number: num,
                                    frame,
                                    current,
                                    needs_area: plan_waits_for(num - 1),
                                    presence_bits: bits,
                                    still_skip_mode: still_mode_for(num, current),
                                }
                            })
                            .collect();
                        let frames = u64::try_from(entries.len()).unwrap_or(0);
                        let before = ahead.iter().map(|batch| batch.frames).sum();
                        let Ok(prepared) = fresh.prepare_replay_batch(
                            entries,
                            before,
                            allow_dual_split,
                            Some(step_bands),
                        ) else {
                            *failed = true;
                            return false;
                        };
                        new = Some((prepared, frames, retained));
                    }
                    let begin = |(prepared, frames, retained)| BatchAhead {
                        result: start(prepared, &step_bands_arc),
                        frames,
                        retained,
                    };
                    loop {
                        if new.is_none() && !take_over_all {
                            return true;
                        }
                        if new.is_some() && ahead.len() + 1 < at_once {
                            ahead.extend(new.take().map(begin));
                            continue;
                        }
                        let Some(batch) = ahead.pop_front() else {
                            return true;
                        };
                        // Usually it is measured by now, and the new one starts beside the detectors.
                        // Otherwise the new one starts at once, so that no thread waits.
                        let mut measured = batch.result.try_recv().ok();
                        if measured.is_none() {
                            ahead.extend(new.take().map(begin));
                            measured = batch.result.recv().ok();
                        }
                        let Some(measured) = measured else {
                            // Its thread panicked, and the scope passes that on.
                            *failed = true;
                            return false;
                        };
                        if !measured.verify_ok {
                            fresh.recycle_precomputed_replay_batch(measured, Some(spare_cap));
                            *failed = true;
                            return false;
                        }
                        if let Some(tracker) = still_tracker.as_mut() {
                            for (num, frame) in batch.retained {
                                tracker.note_frame(num, frame);
                            }
                        }
                        let (go_on, beside) = step_bands.join(
                            || {
                                consume_ready(
                                    measured,
                                    step_bands,
                                    fresh,
                                    kept,
                                    replayed,
                                    still_tracker,
                                    measured_end,
                                    needs_retry,
                                    still_skip_retry,
                                    failed,
                                    spare_cap,
                                )
                            },
                            || new.take().map(begin),
                        );
                        ahead.extend(beside);
                        if !go_on {
                            return false;
                        }
                    }
                };
                let first_ts = (first >= 1 && first <= frames).then(|| timeline.timestamp(first));
                let own_bands = Arc::clone(&worker_bands.worker);
                own_bands.scope_in_place(|scope| {
                    let start = |prepared: super::PreparedReplayBatch<'static>,
                                 bands: &Arc<Bands>| {
                        let (done, result) = mpsc::sync_channel(1);
                        let bands = Arc::clone(bands);
                        let measure = move || {
                            // Nobody waits for it any more when the worker has stopped.
                            let _ = done.send(Analyzer::run_precompute_replay_batch(
                                prepared,
                                &bands,
                                worker_scratch_pool,
                                max_worker_pool,
                                Some(verify),
                            ));
                        };
                        match scope {
                            Some(scope) => scope.spawn(move |_| measure()),
                            None => measure(),
                        }
                        result
                    };
                    read_stretch(
                        reader,
                        u64::from(first - 1),
                        u64::from(last - 1),
                        first_ts,
                        &need_frame,
                        &mut |position, maybe_frame| {
                            let Some(number) =
                                position.checked_add(1).and_then(|n| u32::try_from(n).ok())
                            else {
                                failed = true;
                                return false;
                            };
                            if number != expected || number == 0 || number > frames {
                                failed = true;
                                return false;
                            }
                            let bits = local_presence.get(&number).copied().unwrap_or_else(|| {
                                presence.get(number as usize).copied().unwrap_or(0)
                            });
                            if maybe_frame.is_none() {
                                // Pre-trial frame skipped by reader because every active stage had known presence.
                                let Some(tfrom) = trial_from else {
                                    failed = true;
                                    return false;
                                };
                                if number + 1 >= tfrom {
                                    failed = true;
                                    return false;
                                }
                                if number >= plan.from {
                                    for (i, stage) in fresh.patterns.iter().enumerate() {
                                        if stage.detector.is_some() {
                                            if safe_froms.is_some_and(|sf| {
                                                number < sf.get(i).copied().unwrap_or(plan.from)
                                            }) {
                                                continue;
                                            }
                                            let code =
                                                if i < 8 { (bits >> (2 * i)) & 3 } else { 0 };
                                            if code != 1 && code != 2 {
                                                failed = true;
                                                return false;
                                            }
                                        }
                                    }
                                    pending_pretrial.push((number, None, bits));
                                    if pending_pretrial.len() >= pretrial_cap
                                        && !flush_pretrial(
                                            &mut pending_pretrial,
                                            &mut fresh,
                                            local_presence,
                                            &mut failed,
                                        )
                                    {
                                        return false;
                                    }
                                }
                                expected += 1;
                                return true;
                            }
                            let frame = maybe_frame.expect("checked Some above");
                            if frame.timestamp() != timeline.timestamp(number)
                                || frame.format() != &format
                            {
                                failed = true;
                                return false;
                            }
                            if let Some(tfrom) = trial_from
                                && number < tfrom
                            {
                                expected += 1;
                                if number >= plan.from {
                                    let frame_arc = Arc::new(frame);
                                    pending_pretrial.push((
                                        number,
                                        Some(Arc::clone(&frame_arc)),
                                        bits,
                                    ));
                                    if number + 1 < tfrom {
                                        if pending_pretrial.len() >= pretrial_cap
                                            && !flush_pretrial(
                                                &mut pending_pretrial,
                                                &mut fresh,
                                                local_presence,
                                                &mut failed,
                                            )
                                        {
                                            return false;
                                        }
                                        return true;
                                    }
                                    if !flush_pretrial(
                                        &mut pending_pretrial,
                                        &mut fresh,
                                        local_presence,
                                        &mut failed,
                                    ) {
                                        return false;
                                    }
                                    fresh.try_resync_pattern_peers();
                                    let current = plan_waits_for(number);
                                    let still_mode = still_mode_for(number, current);
                                    for (i, stage) in fresh.patterns.iter_mut().enumerate() {
                                        if let Some(detector) = stage.detector.as_mut() {
                                            detector.history_only = !current;
                                            detector.known_empty_map =
                                                !current && i < 8 && ((bits >> (2 * i)) & 3) == 1;
                                            detector.set_still_skip_mode(still_mode);
                                        }
                                    }
                                    if fresh.analyse_patterns(&frame_arc, None).is_err() {
                                        failed = true;
                                        return false;
                                    }
                                    if allow_still_skip
                                    && fresh
                                        .patterns
                                        .iter()
                                        .filter_map(|s| s.detector.as_ref())
                                        .any(
                                        crate::pattern::PatternDetector::stillness_skip_ambiguous,
                                    )
                                {
                                    still_skip_retry = true;
                                    return false;
                                }
                                    return true;
                                }
                                if !verify(position, &frame) {
                                    failed = true;
                                    return false;
                                }
                                if number + 1 < tfrom {
                                    return true;
                                }
                                fresh.try_resync_pattern_peers();
                                if fresh.analyse_patterns(&frame, None).is_err() {
                                    failed = true;
                                    return false;
                                }
                                return true;
                            }
                            if !pending_pretrial.is_empty()
                                && !flush_pretrial(
                                    &mut pending_pretrial,
                                    &mut fresh,
                                    local_presence,
                                    &mut failed,
                                )
                            {
                                return false;
                            }
                            if can_batch && number >= min_batch_measure {
                                expected += 1;
                                pending_batch.push((number, frame, bits));
                                if pending_batch.len() >= batch_cap || number == last {
                                    return flush_pending(
                                        &mut pending_batch,
                                        &mut ahead,
                                        &start,
                                        number == last,
                                        &mut fresh,
                                        &mut kept,
                                        &mut replayed,
                                        &mut still_tracker,
                                        &mut measured_end,
                                        &mut needs_retry,
                                        &mut still_skip_retry,
                                        &mut failed,
                                    );
                                }
                                return true;
                            }
                            if !verify(position, &frame) {
                                failed = true;
                                return false;
                            }
                            let needs_area = plan_waits_for(number - 1);
                            let current = plan_waits_for(number);
                            let still_mode = still_mode_for(number, current);
                            for (i, stage) in fresh.patterns.iter_mut().enumerate() {
                                if let Some(detector) = stage.detector.as_mut() {
                                    detector.history_only = !current;
                                    detector.known_empty_map =
                                        !current && i < 8 && ((bits >> (2 * i)) & 3) == 1;
                                    detector.set_still_skip_mode(still_mode);
                                }
                            }
                            expected += 1;
                            let measures = number >= plan.from;
                            if measures && !needs_area {
                                for stage in &mut fresh.patterns {
                                    if let Some(detector) = stage.detector.as_mut() {
                                        detector.skip_area();
                                    }
                                }
                            }
                            if fresh
                                .analyse_patterns(&frame, measures.then_some(&mut kept))
                                .is_err()
                            {
                                failed = true;
                                return false;
                            }
                            if let Some((requested, deadline)) = first_entry_due
                                && (number + 1 == deadline || number == requested)
                            {
                                let valid = fresh
                                    .patterns
                                    .iter()
                                    .filter_map(|s| s.detector.as_ref())
                                    .all(|d| d.history_settled_before(deadline));
                                if !valid {
                                    needs_retry = true;
                                    return false;
                                }
                            }
                            if allow_still_skip
                                && fresh
                                    .patterns
                                    .iter()
                                    .filter_map(|s| s.detector.as_ref())
                                    .any(crate::pattern::PatternDetector::stillness_skip_ambiguous)
                            {
                                still_skip_retry = true;
                                return false;
                            }
                            if number == last && number == frames {
                                if fresh.end_patterns(ledger_stated, &mut kept).is_err() {
                                    failed = true;
                                    return false;
                                }
                                measured_end = fresh.timeline.as_ref().map(Timeline::end_of_newest);
                            }
                            if let Some(tracker) = still_tracker.as_mut()
                                && plan_waits_for(number)
                            {
                                tracker.note_frame(number, Arc::new(frame));
                            }
                            for item in std::mem::take(&mut kept) {
                                if let Some(measured) = item.number()
                                    && plan_waits_for(measured)
                                {
                                    if let Some(tracker) = still_tracker.as_mut() {
                                        tracker.observe(measured, &item);
                                    }
                                    replayed.push((measured, item));
                                }
                            }
                            true
                        },
                    );
                    if !failed && !needs_retry && !still_skip_retry && !pending_pretrial.is_empty()
                    {
                        let _ = flush_pretrial(
                            &mut pending_pretrial,
                            &mut fresh,
                            local_presence,
                            &mut failed,
                        );
                    }
                    if !failed
                        && !needs_retry
                        && !still_skip_retry
                        && (!pending_batch.is_empty() || !ahead.is_empty())
                    {
                        flush_pending(
                            &mut pending_batch,
                            &mut ahead,
                            &start,
                            true,
                            &mut fresh,
                            &mut kept,
                            &mut replayed,
                            &mut still_tracker,
                            &mut measured_end,
                            &mut needs_retry,
                            &mut still_skip_retry,
                            &mut failed,
                        );
                    }
                });
                let final_spare_cap = batch_cap;
                for batch in ahead.drain(..) {
                    if let Ok(unused) = batch.result.recv() {
                        fresh.recycle_precomputed_replay_batch(unused, Some(final_spare_cap));
                    }
                }
                fresh.trim_replay_spares(final_spare_cap);
                let scratches: Vec<_> = fresh
                    .patterns
                    .iter_mut()
                    .map(|s| {
                        s.detector
                            .as_mut()
                            .map(crate::pattern::PatternDetector::take_replay_scratch)
                    })
                    .collect();
                let mut pattern_staging = core::mem::take(&mut fresh.pattern_staging);
                pattern_staging.trim_cold();
                drop(fresh);
                reuse.recycled = Some(RecycledReplayScratch {
                    scratches,
                    pattern_staging,
                });
                if allow_still_skip && still_skip_retry {
                    continue;
                }
                if needs_retry {
                    return Attempt::Retry;
                }
                if expected != last + 1 {
                    failed = true;
                }
                if !failed && let Some(tracker) = still_tracker.take() {
                    tracker.finish();
                }
                return Attempt::Done(StretchOutcome {
                    replayed,
                    measured_end,
                    failed,
                });
            }
            unreachable!("second iteration runs with allow_still_skip = false")
        };

        let split_queue = Mutex::new(VecDeque::from(split_tasks));
        let split_results: Mutex<BTreeMap<(usize, usize), u32>> = Mutex::new(BTreeMap::new());
        let split_mid_trials: Mutex<BTreeMap<(usize, usize), u32>> = Mutex::new(BTreeMap::new());
        let split_presence: Mutex<BTreeMap<u32, u16>> = Mutex::new(BTreeMap::new());
        let probed_presence: OnceLock<BTreeMap<u32, u16>> = OnceLock::new();
        let priority_split: OnceLock<Option<(usize, usize)>> = OnceLock::new();
        let priority_worker_active = AtomicBool::new(false);
        let priority_plan: Mutex<Option<StretchPlan>> = Mutex::new(None);
        #[cfg(test)]
        let par_splits = AtomicU64::new(0);
        #[cfg(test)]
        let par_splits_ref = &par_splits;
        let initial_plans = if has_split_tasks {
            VecDeque::new()
        } else {
            let empty_splits = BTreeMap::new();
            let empty_mid_trials = BTreeMap::new();
            let empty_pres = BTreeMap::new();
            let (mut plans, plan_scores, splits_made) =
                build_stretch_plans(&empty_splits, &empty_mid_trials, &empty_pres);
            #[cfg(test)]
            par_splits.fetch_add(splits_made, Ordering::Relaxed);
            #[cfg(not(test))]
            let _ = splits_made;
            let _ = probed_presence.set(empty_pres);
            let split_opt = half_slots.as_ref().and_then(|_| {
                dominant_priority_split(&plan_scores, worker_count, total_threads, two_models)
            });
            let _ = priority_split.set(split_opt);
            if split_opt.is_some() && !plans.is_empty() {
                priority_worker_active.store(true, Ordering::Release);
                *priority_plan
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(plans.remove(0));
            }
            VecDeque::from(plans)
        };
        let work_queue: Mutex<VecDeque<StretchPlan>> = Mutex::new(initial_plans);
        let outcomes = Mutex::new(Vec::with_capacity(potential_plans));
        thread::scope(|scope| {
            // When the system starts no further thread, the workers it did start must not wait for it.
            let _rendezvous_guard = rendezvous.guard();
            let mut running = Vec::with_capacity(worker_count);
            for worker_idx in 0..worker_count {
                let split_queue = &split_queue;
                let split_results = &split_results;
                let split_mid_trials = &split_mid_trials;
                let split_presence = &split_presence;
                let probed_presence = &probed_presence;
                let priority_split = &priority_split;
                let priority_worker_active = &priority_worker_active;
                let priority_plan = &priority_plan;
                let work_queue = &work_queue;
                let outcomes = &outcomes;
                let build_stretch_plans = &build_stretch_plans;
                let probe_verified_restart_in_gap = &probe_verified_restart_in_gap;
                let witness_check_frame_non_empty = &witness_check_frame_non_empty;
                let run_attempt = &run_attempt;
                let probe_empty_gap = &probe_empty_gap;
                let active_workers = &active_workers;
                let half_slots = half_slots.as_ref();
                let rendezvous = &rendezvous;
                let shared_bands_ref = &shared_bands;
                let shared_worker_pool_ref = &shared_worker_pool;
                running.push(scope.spawn(move || {
                    let _rendezvous_guard = rendezvous.guard();
                    // Declare `_active_guard` BEFORE `_priority_guard` and `worker_bands` so the
                    // worker's isolated Rayon sub-pool AND any claimed half-pool lease drop BEFORE
                    // `priority_worker_active` clears and BEFORE `active_workers` decrements,
                    // so a worker that ends leaves no running threads to those that get larger pools.
                    let _active_guard = ActiveWorkerGuard(active_workers);
                    let mut reader = make_reader();
                    if rendezvous.wait().is_none() {
                        return;
                    }

                    // Phase 0: Parallel mid-stretch empty-gap probing across all gaps >= 200f.
                    // Reuse the already-warm `shared_bands_ref` during Phase 0 so workers NEVER
                    // build and immediately tear down a duplicate 24-thread Rayon pool before
                    // `priority_mode` finalizes the Phase-1/2 thread topology.
                    if has_split_tasks {
                        let mut phase0_presence = BTreeMap::new();
                        loop {
                            let task = split_queue
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner)
                                .pop_front();
                            let Some((s_idx, gap_idx, n_j, n_next)) = task else {
                                break;
                            };
                            match probe_verified_restart_in_gap(
                                &mut reader,
                                shared_bands_ref,
                                stretches[s_idx].from,
                                n_j,
                                n_next,
                                &mut phase0_presence,
                            ) {
                                Some(GapSplit::VerifiedRestart(r)) => {
                                    split_results
                                        .lock()
                                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                                        .insert((s_idx, gap_idx), r);
                                }
                                Some(GapSplit::VerifiedMidTrial(tf)) => {
                                    split_mid_trials
                                        .lock()
                                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                                        .insert((s_idx, gap_idx), tf);
                                }
                                None => {}
                            }
                        }
                        if !phase0_presence.is_empty() {
                            let mut shared = split_presence
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                            merge_presence_maps(&mut shared, &phase0_presence);
                        }
                        let Some(is_leader) = rendezvous.wait() else {
                            return;
                        };
                        if is_leader {
                            let verified = split_results
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                            let verified_mid = split_mid_trials
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                            let merged = std::mem::take(
                                &mut *split_presence
                                    .lock()
                                    .unwrap_or_else(std::sync::PoisonError::into_inner),
                            );
                            let (mut plans, plan_scores, splits_made) =
                                build_stretch_plans(&verified, &verified_mid, &merged);
                            #[cfg(test)]
                            par_splits_ref.fetch_add(splits_made, Ordering::Relaxed);
                            #[cfg(not(test))]
                            let _ = splits_made;
                            let _ = probed_presence.set(merged);
                            let split_opt = half_slots.and_then(|_| {
                                dominant_priority_split(
                                    &plan_scores,
                                    worker_count,
                                    total_threads,
                                    two_models,
                                )
                            });
                            let _ = priority_split.set(split_opt);
                            if split_opt.is_some() && !plans.is_empty() {
                                priority_worker_active.store(true, Ordering::Release);
                                *priority_plan
                                    .lock()
                                    .unwrap_or_else(std::sync::PoisonError::into_inner) =
                                    Some(plans.remove(0));
                            }
                            *work_queue
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner) =
                                VecDeque::from(plans);
                        }
                        if rendezvous.wait().is_none() {
                            return;
                        }
                    }

                    let split_opt = priority_split.get().copied().flatten();
                    let priority_mode = split_opt.is_some();
                    let is_priority_worker = worker_idx == 0 && priority_mode;
                    let mut priority_guard =
                        PriorityWorkerGuard(is_priority_worker.then_some(priority_worker_active));
                    let my_worker_threads = match (is_priority_worker, split_opt) {
                        (true, Some((prio, _))) => prio,
                        (false, Some((_, other))) => other,
                        _ => per_worker_threads,
                    };
                    // On low-core configurations (<= 2 threads per worker), share `shared_bands`
                    // directly instead of splitting into 2-thread private pools so all cores
                    // work-steal across stretches, Phase 1/2 pipelining stays enabled, and no
                    // cores sit idle when a short stretch finishes ahead of a long one.
                    let base_worker_bands = if worker_count > 1 && my_worker_threads >= 3 {
                        core::num::NonZeroUsize::new(my_worker_threads)
                            .and_then(|n| Bands::with_threads(shared_bands_ref.width(), n).ok())
                            .map_or_else(|| Arc::clone(shared_bands_ref), Arc::new)
                    } else {
                        Arc::clone(shared_bands_ref)
                    };
                    let mut worker_bands = WorkerBands::new_with_priority(
                        base_worker_bands,
                        shared_bands_ref,
                        active_workers,
                        half_slots,
                        priority_mode,
                        is_priority_worker,
                        priority_mode.then_some(priority_worker_active),
                    );
                    let mut reuse = WorkerReuse { recycled: None };
                    let mut first_plan = if is_priority_worker {
                        priority_plan
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .take()
                    } else {
                        None
                    };
                    loop {
                        let (plan, is_first_priority_plan) = if let Some(p) = first_plan.take() {
                            (p, true)
                        } else {
                            let Some(p) = work_queue
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner)
                                .pop_front()
                            else {
                                break;
                            };
                            (p, false)
                        };
                        let mut local_presence = BTreeMap::new();
                        if let Some(shared_probed) = probed_presence.get() {
                            for (&k, &bits) in shared_probed.range(plan.from..=plan.last) {
                                local_presence.insert(k, bits);
                            }
                        }
                        let mut settled_outcome = None;
                        let full_len = plan.last - plan.full_first + 1;
                        if !ledger_exact {
                            for (ti, trial) in plan.trials.iter().enumerate() {
                                let mut prefix = trial_prefix_start(
                                    timeline,
                                    patterns_ref,
                                    presence,
                                    Some(&local_presence),
                                    plan.from,
                                    trial.0,
                                );
                                let min_start =
                                    prefix.as_ref().map_or(plan.from, TrialPrefix::start);
                                if !matches!(prefix, Some(TrialPrefix::Exact { .. }))
                                    && trial.0.saturating_sub(min_start) > 64
                                    && let Some(probed) = probe_empty_gap(
                                        &mut reader,
                                        &worker_bands,
                                        shared_worker_pool_ref,
                                        plan.from,
                                        trial.0,
                                        min_start,
                                        &mut local_presence,
                                    )
                                {
                                    prefix = Some(probed);
                                }
                                let (safe_froms, tf) = match &prefix {
                                    Some(p) => (Some(p.safe_froms()), p.start()),
                                    None => (None, plan.full_first),
                                };
                                // Smart Trial Selection: when `ti == 0` lacks a clean `Exact` empty
                                // prefix and a pattern is already active near `trial.0`, probe the
                                // midpoint between `trial.0` and `deadline`. If a pattern is still
                                // active there, the short `dist=132` trial is doomed to fail
                                // `history_settled_before(deadline)` -> skip directly to wider trial
                                // or `full_first`!
                                if ti == 0 && !matches!(prefix, Some(TrialPrefix::Exact { .. })) {
                                    let deadline = crate::pattern::PatternDetector::history_due(
                                        plan.first_inconclusive,
                                        timeline,
                                    );
                                    if deadline <= trial.0 {
                                        continue;
                                    }
                                    let worth_checking_active = plan.trials.len() > 1
                                        || (full_len <= 750 && trial.0.saturating_sub(tf) >= 200);
                                    if worth_checking_active {
                                        let near_lo = trial.0.saturating_sub(16).max(plan.from);
                                        let near_non_empty = (near_lo..trial.0).any(|k| {
                                            let bits = local_presence
                                                .get(&k)
                                                .copied()
                                                .unwrap_or_else(|| {
                                                    presence.get(k as usize).copied().unwrap_or(0)
                                                });
                                            stage_has_non_empty_bit(bits, patterns_ref)
                                        });
                                        if near_non_empty {
                                            let mid = trial.0 + (deadline - trial.0) / 2;
                                            if witness_check_frame_non_empty(
                                                &mut reader,
                                                &worker_bands,
                                                shared_worker_pool_ref,
                                                mid,
                                                &mut local_presence,
                                            ) {
                                                continue;
                                            }
                                        }
                                    }
                                }
                                if let Attempt::Done(done) = run_attempt(
                                    &mut reader,
                                    &worker_bands,
                                    &plan,
                                    Some(trial),
                                    safe_froms,
                                    tf,
                                    plan.last,
                                    &mut local_presence,
                                    &mut reuse,
                                ) {
                                    settled_outcome = Some(done);
                                    break;
                                }
                            }
                        }
                        let outcome = settled_outcome.unwrap_or_else(|| {
                            match run_attempt(
                                &mut reader,
                                &worker_bands,
                                &plan,
                                None,
                                None,
                                plan.full_first,
                                plan.last,
                                &mut local_presence,
                                &mut reuse,
                            ) {
                                Attempt::Done(done) => done,
                                Attempt::Retry => StretchOutcome {
                                    replayed: Vec::new(),
                                    measured_end: None,
                                    failed: true,
                                },
                            }
                        });
                        outcomes
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .push(outcome);
                        // Release `priority_worker_active` as soon as Worker 0 finishes its
                        // dominant `first_plan` and switch Worker 0 back to normal pool slots
                        // (after dropping every reference to the priority sub-pool) so remaining
                        // workers can upgrade smoothly into `half_slots` (`2 × 12t -> 1 × 24t`).
                        if is_first_priority_plan {
                            let has_more_work = !work_queue
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner)
                                .is_empty();
                            if has_more_work {
                                let normal_threads =
                                    split_opt.map_or(per_worker_threads, |(_, other)| other);
                                let normal_bands = if worker_count > 1 && total_threads > 1 {
                                    core::num::NonZeroUsize::new(normal_threads)
                                        .and_then(|n| {
                                            Bands::with_threads(shared_bands_ref.width(), n).ok()
                                        })
                                        .map_or_else(|| Arc::clone(shared_bands_ref), Arc::new)
                                } else {
                                    Arc::clone(shared_bands_ref)
                                };
                                worker_bands.release_priority(normal_bands);
                                priority_guard.release();
                            } else {
                                break;
                            }
                        }
                    }
                }));
            }
            for worker in running {
                if let Err(panic) = worker.join() {
                    std::panic::resume_unwind(panic);
                }
            }
        });

        let outcomes = outcomes
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for outcome in outcomes {
            if outcome.failed {
                ledger.failed = true;
            }
            if let Some(end) = outcome.measured_end {
                ledger.measured_end = Some(end);
            }
            for (measured, item) in outcome.replayed {
                ledger.replayed.insert(measured, item);
            }
        }
        ledger.next = ledger.stretches.len();
        #[cfg(test)]
        {
            ledger.last_par_splits = par_splits.into_inner();
        }
        self.ledger = Some(ledger);
        self.drain_ledger();
        true
    }

    /// Whether every held-back result reached the rule sets. Drops what the replay kept.
    pub(super) fn settle_replay(&mut self, end: Option<Timestamp>) -> Result<bool, AnalysisError> {
        self.flush_async_pattern_bounds();
        if let Some(lazy) = self.lazy_red_share.as_deref_mut() {
            lazy.ensure_planned(&mut self.rules, &mut self.red_cohorts, self.gate);
        }
        if let Some(extra) = self.lazy_red_share_extra.as_deref_mut() {
            extra.ensure_planned(&mut self.rules, &mut self.red_cohorts, self.gate);
        }
        let lazy_ok = self
            .lazy_red_share
            .take()
            .is_none_or(|lazy| !lazy.has_failed() && lazy.is_settled())
            && self
                .lazy_red_share_extra
                .take()
                .is_none_or(|extra| !extra.has_failed() && extra.is_settled());
        if let Some(measured) = self.ledger.as_ref().and_then(|ledger| ledger.measured_end) {
            self.end_last_frame(end)?;
            if self.timeline.as_ref().map(Timeline::end_of_newest) != Some(measured) {
                return Ok(false);
            }
        }
        if let Some(ledger) = self.ledger.as_mut() {
            let _ = ledger.flush_sampled_pending();
            ledger.release_previous(false);
        }
        self.drain_ledger();
        Ok(lazy_ok
            && self
                .ledger
                .take()
                .is_none_or(|ledger| !ledger.failed && ledger.backlog.is_empty()))
    }
}

/// Merges two sorted lists of 1-based inclusive stretches into sorted, non-overlapping intervals.
fn merge_sorted_stretches(a: &[(u32, u32)], b: &[(u32, u32)]) -> Vec<(u32, u32)> {
    if b.is_empty() {
        return a.to_vec();
    }
    if a.is_empty() {
        return b.to_vec();
    }
    let mut all = Vec::with_capacity(a.len() + b.len());
    all.extend_from_slice(a);
    all.extend_from_slice(b);
    all.sort_unstable();
    let mut merged: Vec<(u32, u32)> = Vec::with_capacity(all.len());
    for (first, last) in all {
        if let Some((_, prev_last)) = merged.last_mut()
            && first <= prev_last.saturating_add(1)
        {
            *prev_last = (*prev_last).max(last);
        } else {
            merged.push((first, last));
        }
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::{
        Checkpoint, Entry, Ledger, PhaseState, PreScanScratch, REPLAY_BATCH_FRAMES, Restart,
        Stretch, batches_at_once,
    };
    use crate::analysis::Analyzer;
    use crate::analysis::ParallelAnalyzer;
    use crate::analysis::parallel::ReplayWindow;
    use crate::bands::Bands;
    use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
    use crate::frame::{
        BitDepth, FieldOrder, Frame, FrameFormat, Pixels, PlanePool, TimeBase, Timestamp,
    };
    use crate::pattern::{Band, DetectorKey, Timeline};
    use crate::rule_set::{ITU_R_BT1702_3, Interval, RuleSet};
    use crate::viewing_condition::ViewingCondition;
    use std::collections::{BTreeMap, VecDeque};
    use std::num::NonZeroUsize;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, mpsc};
    use std::thread;
    use std::time::Duration;

    fn dummy_key() -> DetectorKey {
        DetectorKey {
            photometry: 0,
            critical_difference: ITU_R_BT1702_3.luminance_flash.critical_difference,
            least_pairs: 5,
            checkerboards_exempt: false,
            time_on_screen: Interval::fraction(1, 2),
        }
    }

    #[test]
    fn multi_point_checkpoint_resumes_earlier_trial_after_win_retry() {
        let mut cp = Checkpoint {
            from: 100,
            next: 100,
            stages: vec![(
                dummy_key(),
                Band::new(ViewingCondition::Default, 64, 64),
                None,
                PhaseState {
                    reference: 100,
                    latest: 100,
                    recent: VecDeque::new(),
                    failed: false,
                },
            )],
            snapshots: VecDeque::new(),
            scratch: PreScanScratch::default(),
        };
        cp.record_snapshot();
        for n in 101..=340_u32 {
            cp.next = n;
            cp.stages[0].3.reference = n;
            cp.stages[0].3.latest = n;
            cp.maybe_record_snapshot();
        }

        // Before win_retry: trials[0] = 350 -> selects current `cp.next == 340`.
        let (resume_0, states_0) = cp.select_for(100, 350, 120).expect("resumes trials[0]");
        assert_eq!(resume_0, 340);
        assert_eq!(states_0[0].latest, 340);

        // After win_retry pops trials[0]=350 and falls back to trials[1]=260 (`< cp.next=340`):
        // multi-point Checkpoint selects the latest snapshot with `snap.next < 260` (`244`)!
        assert!(cp.can_resume(100, 260, 120));
        let (resume_1, states_1) = cp.select_for(100, 260, 120).expect("resumes trials[1]");
        assert_eq!(resume_1, 244);
        assert_eq!(states_1[0].latest, 244);

        // Even earlier trial `trials[2]=160` selects snapshot `148`.
        let (resume_2, states_2) = cp.select_for(100, 160, 120).expect("resumes trials[2]");
        assert_eq!(resume_2, 148);
        assert_eq!(states_2[0].latest, 148);

        // Once eviction passes snapshot `244`, pruning removes stale snapshots and returns `None`.
        cp.prune_snapshots(250);
        assert!(!cp.can_resume(100, 260, 250));
        assert!(cp.select_for(100, 260, 250).is_none());
    }

    #[test]
    fn needs_empty_proof_and_force_unsampled_duty_cycle() {
        let mut ledger = Ledger {
            rule_sets: vec![ITU_R_BT1702_3],
            viewing_condition: ViewingCondition::Default,
            pending: None,
            backlog: VecDeque::new(),
            replayed: BTreeMap::new(),
            stretches: Vec::new(),
            next: 0,
            run: None,
            phase: None,
            restart: None,
            candidate: None,
            empty_from: None,
            previous: None,
            stated: None,
            measured_end: None,
            failed: false,
            presence: Vec::new(),
            retry: false,
            exact: false,
            read_from_memory: 0,
            recent: VecDeque::new(),
            sampled_pending: VecDeque::new(),
            last_unverified_mask: 0,
            exact_dropped: [None; 8],
            in_dropped_span: false,
            consecutive_retro: 0,
            bound_scratches: Vec::new(),
            last_par_splits: 0,
            inconclusive: 0,
        };

        // Bug A regression: once an empty streak settles into a restart (`last_cp >= empty_from`),
        // `needs_empty_proof_at` MUST turn OFF immediately for the next 200 frames.
        ledger.empty_from = Some(100);
        assert!(ledger.needs_empty_proof_at(105));
        let dummy_restart = Arc::new(Restart {
            photometries: Vec::new(),
            ever_non_grey: false,
            stages: Vec::new(),
        });
        ledger.restart = Some((120, Arc::clone(&dummy_restart)));
        assert!(!ledger.needs_empty_proof_at(121));
        assert!(!ledger.needs_empty_proof_at(319));
        // After 200+ frames without a new checkpoint, periodic 24-frame window triggers.
        assert!(ledger.needs_empty_proof_at(320));
        assert!(ledger.needs_empty_proof_at(343));
        assert!(!ledger.needs_empty_proof_at(344));

        // Bug B regression: after 240+ frames without a checkpoint, `force_unsampled_for_empty_proof`
        // turns ON inside the `needs_empty_proof_at` window (e.g. 480..504 for last_cp=120).
        assert!(!ledger.force_unsampled_for_empty_proof(320)); // 320 - 120 = 200 < 240
        assert!(ledger.force_unsampled_for_empty_proof(480)); // 480 - 120 = 360 >= 240 && 480%160 == 0
        assert!(!ledger.force_unsampled_for_empty_proof(510));
    }

    #[test]
    fn async_window_replay_advances_past_skipped_stretch0_and_settles_stretch1() {
        let format = FrameFormat {
            width: 64,
            height: 64,
            bit_depth: BitDepth::new(8).expect("8 bits"),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::Srgb,
                matrix: Matrix::Identity,
                range: Range::Full,
            },
            field_order: FieldOrder::Progressive,
        };
        let rules = [ITU_R_BT1702_3];
        let mut analyzer = Analyzer::new(&rules, ViewingCondition::Default, format).unwrap();
        analyzer.bands = Arc::new(Bands::with_threads(64, NonZeroUsize::new(4).unwrap()).unwrap());
        analyzer.enable_async_pattern_bounds(2);
        analyzer.enable_pattern_replay(&rules, ViewingCondition::Default);
        assert!(analyzer.use_async_window());

        let tb = TimeBase::new(1, 25).unwrap();
        let mut timeline = Timeline::new(tb);
        let mut window = ReplayWindow::default();
        window.budget = 64 * 1024 * 1024;
        for n in 1..=35_u32 {
            timeline.push(i64::from(n));
            if n >= 20 {
                let frame = Frame::new(
                    format,
                    Timestamp {
                        pts: i64::from(n),
                        time_base: tb,
                    },
                    Pixels::PackedRgb(vec![16_u16; 64 * 64 * 3]),
                )
                .unwrap();
                window.pictures.push_back(Arc::new(frame));
            }
        }
        analyzer.timeline = Some(timeline);
        analyzer.frames = 35;

        let restart_at_32 = analyzer.restart_after_newest();
        let restart_at_25 = analyzer.restart_after_newest();
        let ledger = analyzer.ledger.as_deref_mut().expect("ledger enabled");
        ledger.exact = false;
        ledger.restart = Some((32, restart_at_32.expect("restart")));
        // Stretch #0: `from = 2`, `last_inconclusive = 5`, `trials = []` -> unresumable in memory
        // because `oldest = 20 > first = 1`.
        ledger.stretches.push(Stretch {
            from: 2,
            restart: None,
            last_inconclusive: 5,
            trials: Vec::new(),
            read: None,
            window_skipped: false,
        });
        // Stretch #1: `from = 25`, `last_inconclusive = 27`, closed by `restart = 32`,
        // completely inside the in-memory window `20..=35`!
        ledger.stretches.push(Stretch {
            from: 25,
            restart: restart_at_25,
            last_inconclusive: 27,
            trials: Vec::new(),
            read: None,
            window_skipped: false,
        });
        for n in 2..=30_u32 {
            let is_inconc = (2..=5).contains(&n) || (25..=27).contains(&n);
            ledger.backlog.push_back(Entry {
                number: n,
                reported: true,
                bounds: if is_inconc { None } else { Some(Vec::new()) },
            });
        }

        // Step and join the async window worker: Stretch #0 MUST be marked `window_skipped`
        // (and retained for post-Pass-1 replay), while Stretch #1 MUST be replayed and removed!
        analyzer.step_async_window(Some(&window));
        analyzer.join_async_window();

        let ledger = analyzer.ledger.as_deref().expect("ledger active");
        assert!(!ledger.failed);
        assert_eq!(
            ledger.stretches.len(),
            1,
            "stretch #1 should be settled and removed"
        );
        assert_eq!(ledger.stretches[0].from, 2);
        assert!(ledger.stretches[0].window_skipped);
        for n in 25..=27_u32 {
            assert!(
                ledger.replayed.contains_key(&n),
                "stretch #1 frame {n} should be replayed in memory"
            );
        }
    }

    fn make_yuv8_test_frame(
        width: usize,
        height: usize,
        pts: i64,
        y_fn: impl Fn(usize, usize) -> u8,
        blue_chroma: u8,
        red_chroma: u8,
    ) -> Frame {
        let format = FrameFormat {
            width: u32::try_from(width).expect("width"),
            height: u32::try_from(height).expect("height"),
            bit_depth: BitDepth::new(8).expect("8 bits"),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Bt709,
                range: Range::Narrow,
            },
            field_order: FieldOrder::Progressive,
        };
        let mut y = vec![16_u8; width * height];
        for row in 0..height {
            for col in 0..width {
                y[row * width + col] = y_fn(col, row);
            }
        }
        let cw = width / 2;
        let ch = height / 2;
        Frame::new(
            format,
            Timestamp {
                pts,
                time_base: TimeBase::new(1, 24).expect("24 fps"),
            },
            Pixels::PlanarYCbCr8 {
                subsampling: crate::frame::ChromaSubsampling::Cs420,
                y,
                cb: vec![blue_chroma; cw * ch],
                cr: vec![red_chroma; cw * ch],
            },
        )
        .expect("valid yuv8 frame")
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "differential test covering 12 distinct frame types across all 6 rule sets"
    )]
    fn fused_lum_q_witness_matches_exact_has_any_pattern_pixel_across_frame_types() {
        use super::{WitnessStop, build_witness_photo_groups, witness_frames_parallel};
        use crate::pattern::{
            PreScanScratch, has_any_pattern_pixel_with_blocks, witness_frame_with_blocks_serial,
        };
        use crate::rule_set::{ISO_9241_391, NHK_JBA_2020, OFCOM_ANNEX_1, TRACE_2024, WCAG_2_3_1};
        use std::sync::Mutex;

        let width = 128_usize;
        let height = 64_usize;
        let frames: Vec<Frame> = vec![
            // 0: Uniform dark
            make_yuv8_test_frame(width, height, 0, |_, _| 20, 128, 128),
            // 1: Uniform bright
            make_yuv8_test_frame(width, height, 1, |_, _| 230, 128, 128),
            // 2: Low-contrast sub-threshold stripes
            make_yuv8_test_frame(
                width,
                height,
                2,
                |x, _| if (x / 4).is_multiple_of(2) { 40 } else { 52 },
                128,
                128,
            ),
            // 3: Near-threshold boundary stripes (~20 cd/m2 step)
            make_yuv8_test_frame(
                width,
                height,
                3,
                |x, _| if (x / 4).is_multiple_of(2) { 30 } else { 112 },
                128,
                128,
            ),
            // 4: Dark-background strong vertical stripes (< 160 cd/m2: BT.1886 peer agrees)
            make_yuv8_test_frame(
                width,
                height,
                4,
                |x, _| if (x / 4).is_multiple_of(2) { 24 } else { 180 },
                128,
                128,
            ),
            // 5: Bright-background stripes (>= 160 cd/m2: ITU-R vs NHK/JBA peer disagrees)
            make_yuv8_test_frame(
                width,
                height,
                5,
                |x, _| if (x / 4).is_multiple_of(2) { 196 } else { 235 },
                128,
                128,
            ),
            // 6: Saturated red stripes
            make_yuv8_test_frame(
                width,
                height,
                6,
                |x, _| if (x / 4).is_multiple_of(2) { 24 } else { 170 },
                90,
                240,
            ),
            // 7: Fine checkerboard (tests checkerboards_exempt differences)
            make_yuv8_test_frame(
                width,
                height,
                7,
                |x, y| {
                    if ((x / 4) + (y / 4)).is_multiple_of(2) {
                        24
                    } else {
                        220
                    }
                },
                128,
                128,
            ),
            // 8: High-contrast incoherent texture (many edges, no regular coherent stripes)
            make_yuv8_test_frame(
                width,
                height,
                8,
                |x, y| {
                    let h = x
                        .wrapping_mul(2_654_435_761)
                        .wrapping_add(y.wrapping_mul(2_246_822_519));
                    if (h >> 16).is_multiple_of(2) { 24 } else { 220 }
                },
                128,
                128,
            ),
            // 9: Diagonal stripes
            make_yuv8_test_frame(
                width,
                height,
                9,
                |x, y| {
                    if ((x + y) / 4).is_multiple_of(2) {
                        24
                    } else {
                        220
                    }
                },
                128,
                128,
            ),
            // 10: Horizontal stripes
            make_yuv8_test_frame(
                width,
                height,
                10,
                |_, y| if (y / 4).is_multiple_of(2) { 24 } else { 220 },
                128,
                128,
            ),
            // 11: Dot lattice pattern (exercises Projection::find_view fallback)
            make_yuv8_test_frame(
                width,
                height,
                11,
                |x, y| {
                    if x % 6 < 2 && y % 6 < 2 { 220 } else { 24 }
                },
                128,
                128,
            ),
        ];

        let format = *frames[0].format();
        let all6 = [
            ITU_R_BT1702_3,
            OFCOM_ANNEX_1,
            ISO_9241_391,
            NHK_JBA_2020,
            WCAG_2_3_1,
            TRACE_2024,
        ];
        let mut analyzer = Analyzer::new(&all6, ViewingCondition::Default, format).unwrap();
        // Push one bright frame so any stand-in peer detaches and all pattern stages are active.
        analyzer.push(&frames[5]).unwrap();
        let groups = build_witness_photo_groups(&analyzer.patterns, &analyzer.photometries);
        assert!(
            groups.len() >= 2,
            "All-6 should exercise fused dual-photo witnessing"
        );
        let all_mask: u16 = groups.iter().fold(0_u16, |acc, g| acc | g.stage_mask);
        let jobs: Vec<(u32, u16, Arc<Frame>)> = frames
            .iter()
            .enumerate()
            .map(|(i, f)| {
                (
                    u32::try_from(i + 1).expect("idx"),
                    all_mask,
                    Arc::new(f.clone()),
                )
            })
            .collect();
        let bands = Bands::with_threads(width, NonZeroUsize::new(4).unwrap()).unwrap();
        let pool = Mutex::new(Vec::new());
        let fused =
            witness_frames_parallel(jobs, &groups, width, &bands, &pool, 4, WitnessStop::None);
        let fused_map: BTreeMap<(u32, usize), bool> =
            fused.into_iter().map(|(k, s, f)| ((k, s), f)).collect();

        // Compare every (frame, stage) against exact `has_any_pattern_pixel_with_blocks`.
        let local_bands = Bands::new(width);
        let mut lum = Vec::new();
        let mut blocks = Vec::new();
        let mut codes = Vec::new();
        let mut scratch = PreScanScratch::default();
        let mut saw_true = false;
        let mut saw_false = false;
        for (idx, frame) in frames.iter().enumerate() {
            let k = u32::try_from(idx + 1).expect("idx");
            for (stage_idx, stage) in analyzer.patterns.iter().enumerate() {
                if stage.detector.is_none() && stage.stand_in.is_none() {
                    continue;
                }
                let photo = &analyzer.photometries[stage.key.photometry].photometer;
                let range = witness_frame_with_blocks_serial(
                    frame,
                    photo,
                    &mut lum,
                    &mut blocks,
                    &mut codes,
                );
                let expected = has_any_pattern_pixel_with_blocks(
                    &lum,
                    width,
                    range,
                    Some(&blocks),
                    stage.key.critical_difference,
                    &stage.band,
                    stage.key.least_pairs,
                    stage.key.checkerboards_exempt,
                    &local_bands,
                    &mut scratch,
                );
                saw_true |= expected;
                saw_false |= !expected;
                let got = fused_map
                    .get(&(k, stage_idx))
                    .copied()
                    .expect("every active stage witnessed");
                assert_eq!(
                    got, expected,
                    "fused lum_q witness mismatch on frame {idx} stage {stage_idx}"
                );
            }
        }
        assert!(
            saw_true && saw_false,
            "test must cover both true and false witnesses"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "differential test exercising 1-stretch empty-gap probe, continuous pattern fallback, multi-stretch parallel replay, and Pass-1 buffer release"
    )]
    fn backward_empty_gap_probe_and_parallel_replay_match_direct_on_single_and_multi_stretch() {
        use crate::analysis::{Offered, ParallelAnalyzer};
        use crate::rule_set::{ISO_9241_391, NHK_JBA_2020, OFCOM_ANNEX_1, TRACE_2024, WCAG_2_3_1};
        use std::sync::atomic::{AtomicUsize, Ordering};

        let all6 = [
            ITU_R_BT1702_3,
            OFCOM_ANNEX_1,
            ISO_9241_391,
            NHK_JBA_2020,
            WCAG_2_3_1,
            TRACE_2024,
        ];
        let width = 128_usize;
        let height = 64_usize;

        let run_case = |frames: &[Frame], force_unknown_prefix: bool| -> (usize, usize) {
            let format = *frames[0].format();
            let mut direct =
                Analyzer::new(&all6, ViewingCondition::Default, format).expect("direct");
            for frame in frames {
                direct.push(frame).expect("direct push");
            }
            let expected = direct.finish().expect("direct finish");

            let mut parallel = ParallelAnalyzer::new(
                &all6,
                ViewingCondition::Default,
                format,
                NonZeroUsize::new(8).expect("8 threads"),
                true,
                0,
            )
            .expect("parallel");
            parallel.set_pattern_workers(4);
            parallel
                .feed(|offer| {
                    for (idx, frame) in frames.iter().enumerate() {
                        let next = frames.get(idx + 1).map(Frame::timestamp);
                        assert_eq!(offer(frame.clone(), next).unwrap(), Offered::Analysed);
                    }
                })
                .expect("feed");
            parallel.allow_retry();

            // Optionally simulate Pass 1 leaving unknown presence (`0`) across a long prefix
            // (`stretch.from = 1`, `trial.0 = last_inconclusive - 40`) so the backward empty-gap
            // probe MUST run on `trial.0 - stretch.from > 64`.
            let pending_stretches = {
                let primary = parallel.primary_mut();
                primary.flush_async_pattern_bounds();
                primary.release_window();
                let fallback_restart = primary.restart_after_newest();
                let ledger = primary.ledger.as_deref_mut().expect("ledger");
                ledger.prune_settled_stretches();
                if force_unknown_prefix && let Some(stretch) = ledger.stretches.first_mut() {
                    let first_inconc = ledger
                        .backlog
                        .iter()
                        .find(|e| e.number >= stretch.from && e.bounds.is_none())
                        .map(|e| e.number)
                        .expect("stretch has inconclusive frame");
                    // Place `trial.0` ~120 frames before `first_inconc` (before `history_due`,
                    // matching how Pass 1 selects `stretch.trials[0]`), with `stretch.from = 1`
                    // and unknown presence across `1..target_trial`.
                    let target_trial = first_inconc.saturating_sub(120);
                    assert!(
                        target_trial > 80,
                        "fixture must place target_trial > 80 (got {target_trial} from first_inconc={first_inconc})"
                    );
                    let restart = stretch
                        .restart
                        .clone()
                        .or_else(|| ledger.restart.as_ref().map(|(_, r)| Arc::clone(r)))
                        .or(fallback_restart)
                        .expect("restart snapshot");
                    stretch.from = 1;
                    stretch.restart = None;
                    for slot in ledger.presence.iter_mut().take(target_trial as usize) {
                        *slot = 0;
                    }
                    stretch.trials.clear();
                    stretch.trials.push((target_trial, restart));
                }
                ledger.stretches.len()
            };
            assert!(
                pending_stretches >= 1,
                "fixture must produce >= 1 replay stretch"
            );

            let decoded_frames = AtomicUsize::new(0);
            let handled = parallel.replay_parallel(
                None,
                4,
                || (),
                |(), first, last, _first_ts, need_frame, emit| {
                    for pos in first..=last {
                        if need_frame(pos) {
                            decoded_frames.fetch_add(1, Ordering::Relaxed);
                            let f = frames[usize::try_from(pos).expect("pos")].clone();
                            if !emit(pos, Some(f)) {
                                break;
                            }
                        } else if !emit(pos, None) {
                            break;
                        }
                    }
                },
            );
            assert!(
                handled,
                "replay_parallel must handle both 1-stretch and multi-stretch runs"
            );
            let got = parallel
                .finish(None)
                .expect("parallel finish")
                .expect("parallel resolved after release_pass1_buffers");
            assert_eq!(
                got, expected,
                "parallel replay + Pass-1 buffer release must be 100% bit-exact with direct"
            );
            (pending_stretches, decoded_frames.load(Ordering::Relaxed))
        };

        // Case A: Single stretch (`stretches.len() == 1`, 300 frames, stripes at 230..280,
        // `first_inconc ~ 242`, `trial.0 ~ 122`, empty gap right before `trial.0`!).
        // Backward empty-gap probe witnesses ~13 frames before `trial.0`, proves the prefix empty,
        // skips decoding `1..108`, and settles `trial.0` on the first try with 0 retries!
        let case_a: Vec<Frame> = (0..300_i64)
            .map(|pts| {
                if (230..280).contains(&pts) {
                    let shift = usize::try_from((pts % 5) * 2).expect("shift");
                    make_yuv8_test_frame(
                        width,
                        height,
                        pts,
                        |x, _| {
                            if ((x + shift) / 4).is_multiple_of(2) {
                                24
                            } else {
                                220
                            }
                        },
                        128,
                        128,
                    )
                } else if (8..90).contains(&pts) {
                    let base = u8::try_from(40 + (pts % 30)).expect("base");
                    make_yuv8_test_frame(
                        width,
                        height,
                        pts,
                        |_, y| base.saturating_add(u8::try_from(y / 2).expect("y")),
                        128,
                        128,
                    )
                } else {
                    let level = u8::try_from(40 + (pts % 4)).expect("level");
                    make_yuv8_test_frame(width, height, pts, |_, _| level, 128, 128)
                }
            })
            .collect();
        let (st_a, dec_a) = run_case(&case_a, true);
        assert_eq!(
            st_a, 1,
            "Case A must exercise 1-stretch replay_stretches_parallel"
        );
        assert!(
            dec_a < 210,
            "backward empty-gap probe must skip the ~108-frame unknown prefix (decoded {dec_a} of {})",
            case_a.len()
        );

        // Case A2: Single stretch with a small sub-area stripe patch (`found == true`, below the
        // 25% area threshold) across `100..135` (covering `trial.0 ~ 122`), so the immediate
        // probe before `trial.0` finds pattern pixels, exercising non-empty probe abort,
        // `flush_pretrial` parallel stride witnessing, `trial.recent`, and exact parity.
        let case_a2: Vec<Frame> = (0..300_i64)
            .map(|pts| {
                if (230..280).contains(&pts) {
                    let shift = usize::try_from((pts % 5) * 2).expect("shift");
                    make_yuv8_test_frame(
                        width,
                        height,
                        pts,
                        |x, _| {
                            if ((x + shift) / 4).is_multiple_of(2) {
                                24
                            } else {
                                220
                            }
                        },
                        128,
                        128,
                    )
                } else if (100..135).contains(&pts) {
                    make_yuv8_test_frame(
                        width,
                        height,
                        pts,
                        |x, y| {
                            if x < 44 && y < 32 && (x / 4).is_multiple_of(2) {
                                220
                            } else {
                                24
                            }
                        },
                        128,
                        128,
                    )
                } else {
                    let level = u8::try_from(40 + (pts % 4)).expect("level");
                    make_yuv8_test_frame(width, height, pts, |_, _| level, 128, 128)
                }
            })
            .collect();
        let (st_a2, _) = run_case(&case_a2, true);
        assert_eq!(
            st_a2, 1,
            "Case A2 must exercise 1-stretch continuous-pattern replay"
        );

        // Case B: Multiple stretches combining continuous patterns, empty gaps, and red flashes
        // (exercises multi-worker parallel replay + Pass-1 buffer release + finish()).
        let case_b: Vec<Frame> = (0..260_i64)
            .map(|pts| {
                let striped = (10..62).contains(&pts) || (165..220).contains(&pts);
                if striped {
                    let shift = usize::try_from((pts % 6) * 2).expect("shift");
                    make_yuv8_test_frame(
                        width,
                        height,
                        pts,
                        |x, _| {
                            if ((x + shift) / 4).is_multiple_of(2) {
                                24
                            } else {
                                220
                            }
                        },
                        128,
                        128,
                    )
                } else if (90..110).contains(&pts) && pts % 2 == 0 {
                    // Alternating saturated red flash frames to exercise red_detections + cohorts
                    make_yuv8_test_frame(width, height, pts, |_, _| 120, 90, 240)
                } else {
                    make_yuv8_test_frame(width, height, pts, |_, _| 24, 128, 128)
                }
            })
            .collect();
        let (st_b, _) = run_case(&case_b, false);
        assert!(
            st_b >= 2,
            "Case B must exercise multi-stretch parallel replay (got {st_b})"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "unit + differential test covering TrialPrefix::Truncated across multi-stage distinct safe_froms"
    )]
    fn trial_prefix_truncated_preserves_per_stage_safe_froms_and_matches_direct() {
        use super::{TrialPrefix, trial_prefix_start};
        use crate::analysis::{Offered, ParallelAnalyzer};
        use crate::rule_set::{ISO_9241_391, NHK_JBA_2020, OFCOM_ANNEX_1, TRACE_2024, WCAG_2_3_1};
        use std::sync::atomic::{AtomicUsize, Ordering};

        let all6 = [
            ITU_R_BT1702_3,
            OFCOM_ANNEX_1,
            ISO_9241_391,
            NHK_JBA_2020,
            WCAG_2_3_1,
            TRACE_2024,
        ];
        let width = 128_usize;
        let height = 64_usize;

        // Build a 360-frame sequence:
        // - 0..35: dark sub-area stripes
        // - 35..65: bright >=160 cd/m2 stripes (empty for ITU/Ofcom, non-empty for NHK/JBA)
        // - 65..95: completely empty (every stage clears here)
        // - 95..112: dark sub-area stripes
        // - 112..140: bright >=160 cd/m2 stripes (empty for ITU/Ofcom -> distinct later safe_from!)
        // - 140..160: dark sub-area stripes (unknown presence -> Truncated!)
        // - 160..290: non-repeating empty frames (so trial at ~170 settles before deadline ~205)
        // - 290..345: full-screen moving stripes triggering inconclusive pattern stretch.
        let frames: Vec<Frame> = (0..360_i64)
            .map(|pts| {
                if (290..345).contains(&pts) {
                    let shift = usize::try_from((pts % 5) * 2).expect("shift");
                    make_yuv8_test_frame(
                        width,
                        height,
                        pts,
                        |x, _| {
                            if ((x + shift) / 4).is_multiple_of(2) {
                                24
                            } else {
                                220
                            }
                        },
                        128,
                        128,
                    )
                } else if (0..35).contains(&pts)
                    || (95..112).contains(&pts)
                    || (140..160).contains(&pts)
                {
                    make_yuv8_test_frame(
                        width,
                        height,
                        pts,
                        |x, y| {
                            if x < 44 && y < 32 && (x / 4).is_multiple_of(2) {
                                220
                            } else {
                                24
                            }
                        },
                        128,
                        128,
                    )
                } else if (35..65).contains(&pts) || (112..140).contains(&pts) {
                    // Bright-background stripes (>= 160 cd/m2): NHK/JBA counts them, ITU/Ofcom do not.
                    make_yuv8_test_frame(
                        width,
                        height,
                        pts,
                        |x, y| {
                            if x < 44 && y < 32 && (x / 4).is_multiple_of(2) {
                                235
                            } else {
                                196
                            }
                        },
                        128,
                        128,
                    )
                } else {
                    let level = u8::try_from(40 + (pts % 4)).expect("level");
                    make_yuv8_test_frame(width, height, pts, |_, _| level, 128, 128)
                }
            })
            .collect();

        let format = *frames[0].format();
        // Unit check on `trial_prefix_start` with distinct per-stage empty gaps + trailing `code == 0`.
        {
            let mut probe_analyzer =
                Analyzer::new(&all6, ViewingCondition::Default, format).expect("analyzer");
            // Detach all stand-ins by pushing one bright frame.
            probe_analyzer.push(&frames[40]).expect("push");
            let tb = TimeBase::new(1, 24).expect("24 fps");
            let mut tl = Timeline::new(tb);
            for n in 0..200_i64 {
                tl.push(n);
            }
            let active_stages: Vec<usize> = probe_analyzer
                .patterns
                .iter()
                .enumerate()
                .filter(|(_, s)| s.detector.is_some() || s.stand_in.is_some())
                .map(|(i, _)| i)
                .collect();
            assert!(
                active_stages.len() >= 2,
                "All-6 must have >= 2 active pattern stages"
            );
            let mut presence = vec![0_u16; 201];
            for (n, slot) in presence.iter_mut().enumerate().take(200).skip(1) {
                let mut bits = 0_u16;
                for &si in &active_stages {
                    let code = if si == active_stages[0] {
                        if (105..130).contains(&n) {
                            1_u16
                        } else if n >= 130 {
                            0_u16
                        } else {
                            2_u16
                        }
                    } else if (65..95).contains(&n) {
                        1_u16
                    } else if n >= 95 {
                        0_u16
                    } else {
                        2_u16
                    };
                    bits |= code << (2 * si);
                }
                *slot = bits;
            }
            let got = trial_prefix_start(&tl, &probe_analyzer.patterns, &presence, None, 1, 150);
            let Some(TrialPrefix::Truncated { safe_froms, start }) = got else {
                panic!("expected TrialPrefix::Truncated, got {got:?}");
            };
            assert!(
                safe_froms[active_stages[0]] > safe_froms[active_stages[1]],
                "distinct per-stage safe_froms must be preserved: {safe_froms:?}"
            );
            assert_eq!(
                start, safe_froms[active_stages[1]],
                "start must equal min active safe_from"
            );
            assert!(start > 65 && start <= 96, "unexpected start={start}");
        }

        // Differential check: direct vs parallel replay exercising `TrialPrefix::Truncated`
        // with distinct per-stage `safe_froms[i]` in `run_attempt`.
        let mut direct = Analyzer::new(&all6, ViewingCondition::Default, format).expect("direct");
        for frame in &frames {
            direct.push(frame).expect("direct push");
        }
        let expected = direct.finish().expect("direct finish");

        let mut parallel = ParallelAnalyzer::new(
            &all6,
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(8).expect("8 threads"),
            true,
            0,
        )
        .expect("parallel");
        parallel.set_pattern_workers(4);
        parallel
            .feed(|offer| {
                for (idx, frame) in frames.iter().enumerate() {
                    let next = frames.get(idx + 1).map(Frame::timestamp);
                    assert_eq!(offer(frame.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed");
        parallel.allow_retry();

        let target_trial = {
            let primary = parallel.primary_mut();
            primary.flush_async_pattern_bounds();
            primary.release_window();
            let fallback_restart = primary.restart_after_newest();
            let active_stages: Vec<usize> = primary
                .patterns
                .iter()
                .enumerate()
                .filter(|(_, s)| s.detector.is_some() || s.stand_in.is_some())
                .map(|(i, _)| i)
                .collect();
            let ledger = primary.ledger.as_deref_mut().expect("ledger");
            ledger.prune_settled_stretches();
            let stretch = ledger.stretches.first_mut().expect("at least 1 stretch");
            let first_inconc = ledger
                .backlog
                .iter()
                .find(|e| e.number >= stretch.from && e.bounds.is_none())
                .map(|e| e.number)
                .expect("inconclusive frame");
            let target_trial = first_inconc.saturating_sub(132);
            assert!(target_trial >= 162, "target_trial={target_trial}");
            let restart = stretch
                .restart
                .clone()
                .or_else(|| ledger.restart.as_ref().map(|(_, r)| Arc::clone(r)))
                .or(fallback_restart)
                .expect("restart");
            stretch.from = 1;
            stretch.restart = None;
            if ledger.presence.len() <= target_trial as usize {
                ledger.presence.resize(target_trial as usize + 1, 0);
            }
            // Mark 1..66 unknown, 66..=95 proven empty for all stages, 113..=140 proven empty
            // for ITU/Ofcom (stages whose critical difference does not count >= 160 cd/m2), and
            // 141..target_trial unknown so `trial_prefix_start` returns `Truncated` with distinct
            // per-stage `safe_froms[i]` and `start = 96`, skipping 1..95!
            for (n, slot) in ledger
                .presence
                .iter_mut()
                .enumerate()
                .take(target_trial as usize)
                .skip(1)
            {
                let mut bits = 0_u16;
                for &si in &active_stages {
                    let is_itu_like = primary.patterns[si].key.critical_difference
                        == ITU_R_BT1702_3.luminance_flash.critical_difference;
                    let code = u16::from(
                        (66..=95).contains(&n) || (is_itu_like && (113..=140).contains(&n)),
                    );
                    bits |= code << (2 * si);
                }
                *slot = bits;
            }
            stretch.trials.clear();
            stretch.trials.push((target_trial, restart));
            target_trial
        };

        let min_decoded_pos = AtomicUsize::new(usize::MAX);
        let handled = parallel.replay_parallel(
            None,
            4,
            || (),
            |(), first, last, _first_ts, need_frame, emit| {
                for pos in first..=last {
                    if need_frame(pos) {
                        min_decoded_pos
                            .fetch_min(usize::try_from(pos).expect("pos"), Ordering::Relaxed);
                        let f = frames[usize::try_from(pos).expect("pos")].clone();
                        if !emit(pos, Some(f)) {
                            break;
                        }
                    } else if !emit(pos, None) {
                        break;
                    }
                }
            },
        );
        assert!(handled);
        assert!(
            min_decoded_pos.load(Ordering::Relaxed) >= 65,
            "TrialPrefix::Truncated must skip decoding frames before the empty gap (min_pos={}, trial={target_trial})",
            min_decoded_pos.load(Ordering::Relaxed)
        );
        let got = parallel.finish(None).expect("finish").expect("resolved");
        assert_eq!(
            got, expected,
            "TrialPrefix::Truncated must be 100% bit-exact with direct replay"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "tests WitnessStop::AnyStageFound fast-abort, witness scratch reuse, deeper -1440 probe offset, and direct parity"
    )]
    fn probe_empty_gap_fast_abort_deeper_offsets_and_witness_scratch_reuse() {
        use super::{WitnessStop, build_witness_photo_groups, witness_frames_parallel};
        use crate::analysis::{Offered, ParallelAnalyzer};
        use crate::rule_set::{ISO_9241_391, NHK_JBA_2020, OFCOM_ANNEX_1, TRACE_2024, WCAG_2_3_1};
        use std::sync::Mutex;
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

        let all6 = [
            ITU_R_BT1702_3,
            OFCOM_ANNEX_1,
            ISO_9241_391,
            NHK_JBA_2020,
            WCAG_2_3_1,
            TRACE_2024,
        ];
        let width = 128_usize;
        let height = 64_usize;

        // Part 1: Verify `WitnessStop::AnyStageFound` aborts and `witness_lum_b` / `witness_lum_q_b`
        // are populated and retained inside the shared `ReplayBatchWorkerScratch` pool.
        {
            let striped = make_yuv8_test_frame(
                width,
                height,
                0,
                |x, _| if (x / 4).is_multiple_of(2) { 24 } else { 220 },
                128,
                128,
            );
            let bright = make_yuv8_test_frame(
                width,
                height,
                1,
                |x, _| if (x / 4).is_multiple_of(2) { 196 } else { 235 },
                128,
                128,
            );
            let empty = make_yuv8_test_frame(width, height, 2, |_, _| 30, 128, 128);
            let format = *striped.format();
            let mut analyzer = Analyzer::new(&all6, ViewingCondition::Default, format).unwrap();
            analyzer.push(&bright).unwrap();
            let groups = build_witness_photo_groups(&analyzer.patterns, &analyzer.photometries);
            assert!(
                groups.len() >= 2,
                "All-6 exercises dual-photo witness scratch"
            );
            let all_mask: u16 = groups.iter().fold(0_u16, |acc, g| acc | g.stage_mask);
            let pool = Mutex::new(Vec::new());
            let bands = Bands::new(width);
            let aborted = AtomicBool::new(false);
            let res = witness_frames_parallel(
                vec![(1, all_mask, Arc::new(striped.clone()))],
                &groups,
                width,
                &bands,
                &pool,
                4,
                WitnessStop::AnyStageFound(&aborted),
            );
            assert!(
                aborted.load(Ordering::Relaxed),
                "AnyStageFound must set aborted=true on first hit"
            );
            assert!(res.iter().any(|&(_, _, found)| found));
            // Subsequent call with already-set `aborted` must return immediately with 0 work.
            let skipped = witness_frames_parallel(
                vec![(2, all_mask, Arc::new(empty.clone()))],
                &groups,
                width,
                &bands,
                &pool,
                4,
                WitnessStop::AnyStageFound(&aborted),
            );
            assert!(
                skipped.is_empty(),
                "aborted AnyStageFound must skip remaining frames"
            );
            let guard = pool.lock().unwrap();
            assert_eq!(guard.len(), 1, "worker scratch returned to pool");
            assert_eq!(
                guard[0].witness_lum_b.len(),
                width * height,
                "witness_lum_b must be retained in worker scratch"
            );
            assert_eq!(
                guard[0].witness_lum_q_b.len(),
                width * height,
                "witness_lum_q_b must be retained in worker scratch"
            );
        }

        // Part 2: Deeper `-1440` probe offset + fast-abort on `-0`, `-160`, `-640`!
        // Build a 1880-frame sequence:
        // - 0..170: sub-area stripes
        // - 170..235: EMPTY GAP (covers `trial.0 - 1440` around frame ~220!)
        // - 235..1665: continuous sub-area stripes (so probes at `-0`, `-160`, `-640` ALL hit
        //   on `probe_end - 1` and fast-abort, while `-1440` lands in the empty gap!)
        // - 1665..1800: non-repeating empty frames (so `trial.0 = 1665` settles before `deadline`)
        // - 1800..1860: full-screen moving stripes triggering inconclusive stretch.
        let stripe_patch = |pts: i64| {
            make_yuv8_test_frame(
                width,
                height,
                pts,
                |x, y| {
                    if x < 44 && y < 32 && (x / 4).is_multiple_of(2) {
                        220
                    } else {
                        24
                    }
                },
                128,
                128,
            )
        };
        let empty_frame = |pts: i64| {
            let level = u8::try_from(40 + (pts % 4)).expect("level");
            make_yuv8_test_frame(width, height, pts, |_, _| level, 128, 128)
        };
        let frames: Vec<Frame> = (0..1880_i64)
            .map(|pts| {
                if (1800..1860).contains(&pts) {
                    let shift = usize::try_from((pts % 5) * 2).expect("shift");
                    make_yuv8_test_frame(
                        width,
                        height,
                        pts,
                        |x, _| {
                            if ((x + shift) / 4).is_multiple_of(2) {
                                24
                            } else {
                                220
                            }
                        },
                        128,
                        128,
                    )
                } else if (170..235).contains(&pts) || pts >= 1665 {
                    empty_frame(pts)
                } else {
                    stripe_patch(pts)
                }
            })
            .collect();

        let format = *frames[0].format();
        let mut direct = Analyzer::new(&all6, ViewingCondition::Default, format).expect("direct");
        for frame in &frames {
            direct.push(frame).expect("direct push");
        }
        let expected = direct.finish().expect("direct finish");

        let mut parallel = ParallelAnalyzer::new(
            &all6,
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(8).expect("8 threads"),
            true,
            0,
        )
        .expect("parallel");
        parallel.set_pattern_workers(4);
        parallel
            .feed(|offer| {
                for (idx, frame) in frames.iter().enumerate() {
                    let next = frames.get(idx + 1).map(Frame::timestamp);
                    assert_eq!(offer(frame.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed");
        parallel.allow_retry();

        {
            let primary = parallel.primary_mut();
            primary.flush_async_pattern_bounds();
            primary.release_window();
            let fallback_restart = primary.restart_after_newest();
            let ledger = primary.ledger.as_deref_mut().expect("ledger");
            ledger.prune_settled_stretches();
            let stretch = ledger.stretches.first_mut().expect("stretch");
            let first_inconc = ledger
                .backlog
                .iter()
                .find(|e| e.number >= stretch.from && e.bounds.is_none())
                .map(|e| e.number)
                .expect("inconclusive");
            // Place `trial.0 = 1666` (`1666 - 1440 = 226`, inside empty gap `170..235`!), with
            // `first_inconc ~ 1812` so `trial.0` is ~146 frames before `first_inconc` and settles
            // cleanly on the first attempt with 0 retries!
            let t0 = first_inconc.saturating_sub(146).min(1666);
            assert!(
                (1630..=1666).contains(&t0),
                "t0={t0} must place t0 - 1440 inside empty gap 170..235"
            );
            let restart = stretch
                .restart
                .clone()
                .or_else(|| ledger.restart.as_ref().map(|(_, r)| Arc::clone(r)))
                .or(fallback_restart)
                .expect("restart");
            stretch.from = 1;
            stretch.restart = None;
            for slot in ledger.presence.iter_mut().take(t0 as usize) {
                *slot = 0;
            }
            stretch.trials.clear();
            stretch.trials.push((t0, restart));
        }

        let min_pos_seen = AtomicUsize::new(usize::MAX);
        let handled = parallel.replay_parallel(
            None,
            4,
            || (),
            |(), first, last, _first_ts, need_frame, emit| {
                for pos in first..=last {
                    if need_frame(pos) {
                        min_pos_seen
                            .fetch_min(usize::try_from(pos).expect("pos"), Ordering::Relaxed);
                        let f = frames[usize::try_from(pos).expect("pos")].clone();
                        if !emit(pos, Some(f)) {
                            break;
                        }
                    } else if !emit(pos, None) {
                        break;
                    }
                }
            },
        );
        assert!(handled);
        assert!(
            min_pos_seen.load(Ordering::Relaxed) >= 170,
            "deeper -1440 empty-gap probe must skip decoding 0..170 (min_pos={})",
            min_pos_seen.load(Ordering::Relaxed)
        );
        let got = parallel.finish(None).expect("finish").expect("resolved");
        assert_eq!(
            got, expected,
            "deeper -1440 probe + fast-abort + Truncated must be 100% bit-exact with direct"
        );
    }

    #[test]
    fn parallel_replay_four_concurrent_stretches_always_parallel_phase2_matches_direct() {
        use crate::analysis::{Offered, ParallelAnalyzer};
        use crate::rule_set::{ISO_9241_391, NHK_JBA_2020, OFCOM_ANNEX_1, TRACE_2024, WCAG_2_3_1};

        let all6 = [
            ITU_R_BT1702_3,
            OFCOM_ANNEX_1,
            ISO_9241_391,
            NHK_JBA_2020,
            WCAG_2_3_1,
            TRACE_2024,
        ];
        let width = 128_usize;
        let height = 64_usize;

        // 4 distinct striped bursts separated by 120-frame non-repeating empty gaps -> 4 independent
        // stretches replayed concurrently across `workers = 4` (`active = 4 -> 3 -> 2 -> 1`),
        // exercising always-parallel Phase 2 (`phase2_override = None`), always-on Phase 1 / Phase 2
        // pipelining, `allow_dual_split = active <= 1`, batches of `REPLAY_BATCH_FRAMES`, and reused
        // witness scratch buffers!
        let bursts = [(10..62_i64), (185..237), (360..412), (535..587)];
        let frames: Vec<Frame> = (0..620_i64)
            .map(|pts| {
                if bursts.iter().any(|r| r.contains(&pts)) {
                    let shift = usize::try_from((pts % 6) * 2).expect("shift");
                    make_yuv8_test_frame(
                        width,
                        height,
                        pts,
                        |x, _| {
                            if ((x + shift) / 4).is_multiple_of(2) {
                                24
                            } else {
                                220
                            }
                        },
                        128,
                        128,
                    )
                } else {
                    let level = u8::try_from(40 + (pts % 4)).expect("level");
                    make_yuv8_test_frame(width, height, pts, |_, _| level, 128, 128)
                }
            })
            .collect();

        let format = *frames[0].format();
        let mut direct = Analyzer::new(&all6, ViewingCondition::Default, format).expect("direct");
        for frame in &frames {
            direct.push(frame).expect("direct push");
        }
        let expected = direct.finish().expect("direct finish");

        let mut parallel = ParallelAnalyzer::new(
            &all6,
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(8).expect("8 threads"),
            true,
            0,
        )
        .expect("parallel");
        parallel.set_pattern_workers(4);
        parallel
            .feed(|offer| {
                for (idx, frame) in frames.iter().enumerate() {
                    let next = frames.get(idx + 1).map(Frame::timestamp);
                    assert_eq!(offer(frame.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed");
        parallel.allow_retry();

        let pending_stretches = {
            let primary = parallel.primary_mut();
            primary.flush_async_pattern_bounds();
            primary.release_window();
            let ledger = primary.ledger.as_deref_mut().expect("ledger");
            ledger.prune_settled_stretches();
            ledger.stretches.len()
        };
        assert!(
            pending_stretches >= 4,
            "fixture must produce >= 4 concurrent stretches (got {pending_stretches})"
        );

        let handled = parallel.replay_parallel(
            None,
            4,
            || (),
            |(), first, last, _first_ts, need_frame, emit| {
                for pos in first..=last {
                    if need_frame(pos) {
                        let f = frames[usize::try_from(pos).expect("pos")].clone();
                        if !emit(pos, Some(f)) {
                            break;
                        }
                    } else if !emit(pos, None) {
                        break;
                    }
                }
            },
        );
        assert!(handled);
        let got = parallel.finish(None).expect("finish").expect("resolved");
        assert_eq!(
            got, expected,
            "4-stretch concurrent replay with always-parallel Phase 2 + pipelining must be 100% bit-exact"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "unit boundary checks plus end-to-end differential test for worth_probing >= 48"
    )]
    fn worth_probing_threshold_is_48_and_certifies_short_stationary_stretch_bit_exact() {
        use crate::analysis::{Offered, ParallelAnalyzer};
        use crate::rule_set::{ISO_9241_391, OFCOM_ANNEX_1};

        // Part 1: Unit boundary checks for `worth_probing` (>= 48 frames after restart/candidate).
        let mut ledger = Ledger {
            rule_sets: vec![OFCOM_ANNEX_1, ISO_9241_391],
            viewing_condition: ViewingCondition::Default,
            pending: None,
            backlog: VecDeque::new(),
            replayed: BTreeMap::new(),
            stretches: Vec::new(),
            next: 0,
            run: None,
            phase: None,
            restart: None,
            candidate: None,
            empty_from: None,
            previous: None,
            stated: None,
            measured_end: None,
            failed: false,
            presence: Vec::new(),
            retry: false,
            exact: false,
            read_from_memory: 0,
            recent: VecDeque::new(),
            sampled_pending: VecDeque::new(),
            last_unverified_mask: 0,
            exact_dropped: [None; 8],
            in_dropped_span: false,
            consecutive_retro: 0,
            bound_scratches: Vec::new(),
            last_par_splits: 0,
            inconclusive: 0,
        };
        assert!(!ledger.worth_probing(48), "48 - 1 = 47 < 48 must not probe");
        assert!(ledger.worth_probing(49), "49 - 1 = 48 >= 48 must probe");

        let dummy_restart = Arc::new(Restart {
            photometries: Vec::new(),
            ever_non_grey: false,
            stages: Vec::new(),
        });
        ledger.restart = Some((100, Arc::clone(&dummy_restart)));
        assert!(!ledger.worth_probing(147));
        assert!(ledger.worth_probing(148));

        // Once an inconclusive stretch exists with `last_inconclusive >= from`, probing turns off.
        ledger.stretches.push(Stretch {
            from: 100,
            restart: Some(Arc::clone(&dummy_restart)),
            last_inconclusive: 120,
            trials: Vec::new(),
            read: None,
            window_skipped: false,
        });
        assert!(!ledger.worth_probing(200));
        // A newer restart past `last_inconclusive` re-enables probing 48 frames later.
        ledger.restart = Some((150, Arc::clone(&dummy_restart)));
        assert!(!ledger.worth_probing(197));
        assert!(ledger.worth_probing(198));

        // Part 2: End-to-end differential parity on a short (~150f) stationary 30% stripe stretch
        // (under Ofcom + ISO, `least_pairs == 6` and `stationary_area = 40%`), confirming
        // `worth_probing >= 48` stays 100% bit-exact with direct analysis.
        let rules = [OFCOM_ANNEX_1, ISO_9241_391];
        let width = 128_usize;
        let height = 64_usize;
        let frames: Vec<Frame> = (0..150_i64)
            .map(|pts| {
                // Non-repeating background pixel at `(127, 63)` so frames are never luminance
                // repeats, while stationary stripes cover ~31% of the frame (between 25% and 40%).
                let bg = u8::try_from(24 + (pts % 5) * 2).expect("bg");
                if pts >= 85 {
                    make_yuv8_test_frame(
                        width,
                        height,
                        pts,
                        |x, y| {
                            if x < 64 && y < 40 {
                                if (x / 4).is_multiple_of(2) { 24 } else { 220 }
                            } else {
                                bg
                            }
                        },
                        128,
                        128,
                    )
                } else {
                    make_yuv8_test_frame(
                        width,
                        height,
                        pts,
                        |x, y| {
                            // Subtle sub-area stripes in corner so no mid-prefix restart occurs.
                            if x < 48 && y < 16 && (x / 4).is_multiple_of(2) {
                                220
                            } else {
                                bg
                            }
                        },
                        128,
                        128,
                    )
                }
            })
            .collect();
        let format = *frames[0].format();
        let mut direct = Analyzer::new(&rules, ViewingCondition::Default, format).expect("direct");
        for frame in &frames {
            direct.push(frame).expect("direct push");
        }
        let expected = direct.finish().expect("direct finish");

        let mut parallel = ParallelAnalyzer::new(
            &rules,
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            0,
        )
        .expect("parallel");
        parallel.set_pattern_workers(2);
        parallel
            .feed(|offer| {
                for (idx, frame) in frames.iter().enumerate() {
                    let next = frames.get(idx + 1).map(Frame::timestamp);
                    assert_eq!(offer(frame.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed");
        parallel.allow_retry();
        let _ = parallel.replay_parallel(
            None,
            2,
            || (),
            |(), first, last, _first_ts, need_frame, emit| {
                for pos in first..=last {
                    if need_frame(pos) {
                        let f = frames[usize::try_from(pos).expect("pos")].clone();
                        if !emit(pos, Some(f)) {
                            break;
                        }
                    } else if !emit(pos, None) {
                        break;
                    }
                }
            },
        );
        let got = parallel.finish(None).expect("finish").expect("resolved");
        assert_eq!(
            got, expected,
            "worth_probing >= 48 must remain 100% bit-exact with direct analysis"
        );
    }

    /// What some of the stripes do in [`partly_moving_stripes`], the others stand still.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Movement {
        None,
        /// The lowest 8 rows jump between two positions and hold each for 24 frames.
        Plateaus,
        /// The lowest 8 rows are away for one frame in twelve.
        Gaps,
        /// The lowest 8 rows move one way for 12 frames and back for 12.
        Reverse,
        /// The top 8 rows move once at frame 63 and back at frame 86. The check first runs on
        /// frame 97 and keeps the pictures from frame 66 on, so it sees half of the turn.
        TurnStartedBefore,
    }

    /// 240 frames of 128 by 64 pixels with stripes on 31% of the picture from frame 86: over the
    /// 25% limit for changing patterns and within the 40% limit for stationary ones. A few
    /// stripes stand in a corner before, so that no empty picture lets the bounds start afresh.
    fn partly_moving_stripes(movement: Movement) -> Vec<Frame> {
        (0..240_i64)
            .map(|pts| {
                let step = usize::try_from(pts).expect("not negative");
                // The rest of the picture changes on every frame, so no frame repeats.
                let background = u8::try_from(24 + (pts % 5) * 2).expect("8 bits");
                let (shift, away) = match movement {
                    Movement::None => (0, false),
                    Movement::TurnStartedBefore => {
                        (usize::from((62..85).contains(&pts)) * 2, false)
                    }
                    Movement::Plateaus => (step / 24 % 2 * 4, false),
                    Movement::Gaps => (0, step % 12 == 11),
                    Movement::Reverse => {
                        let turn = step % 24;
                        (turn.min(24 - turn), false)
                    }
                };
                let (columns, rows) = if pts >= 85 { (64, 40) } else { (48, 8) };
                make_yuv8_test_frame(
                    128,
                    64,
                    pts,
                    |x, y| {
                        let moves = match movement {
                            Movement::TurnStartedBefore => y < 8,
                            _ => y >= 32,
                        };
                        if x >= columns || y >= rows || (moves && away) {
                            return background;
                        }
                        let x = if moves { x + shift } else { x };
                        if (x / 4).is_multiple_of(2) { 24 } else { 220 }
                    },
                    128,
                    128,
                )
            })
            .collect()
    }

    /// The bounds pass a frame without the detailed pass only on tiles that are stationary
    /// whatever happened before the 32 pictures they keep. The uninterrupted pass knows what
    /// happened, so it has to read every tile with that credit as stationary too.
    #[test]
    fn the_bounds_credit_only_tiles_an_uninterrupted_pass_reads_as_stationary() {
        use crate::analysis::{Offered, ParallelAnalyzer};
        use crate::rule_set::OFCOM_ANNEX_1;

        for movement in [
            Movement::None,
            Movement::Plateaus,
            Movement::Gaps,
            Movement::Reverse,
            Movement::TurnStartedBefore,
        ] {
            let frames = partly_moving_stripes(movement);
            let format = *frames[0].format();
            let rules = [OFCOM_ANNEX_1];
            let mut direct =
                Analyzer::new(&rules, ViewingCondition::Default, format).expect("direct");
            let mut stationary = Vec::new();
            for frame in &frames {
                direct.push(frame).expect("direct push");
                let detector = direct.patterns[0].detector.as_ref().expect("a detector");
                stationary.push(detector.stationary_tiles());
            }
            let expected = direct.finish().expect("direct finish");

            let mut parallel = ParallelAnalyzer::new(
                &rules,
                ViewingCondition::Default,
                format,
                NonZeroUsize::new(4).expect("4 threads"),
                true,
                0,
            )
            .expect("parallel");
            parallel
                .feed(|offer| {
                    for (index, frame) in frames.iter().enumerate() {
                        let next = frames.get(index + 1).map(Frame::timestamp);
                        assert_eq!(offer(frame.clone(), next).unwrap(), Offered::Analysed);
                    }
                })
                .expect("feed");
            let stretches = parallel.replay_stretches(None);

            let bounds = parallel.primary_mut();
            let detector = bounds.patterns[0].detector.as_ref().expect("a detector");
            let tried = detector.tried_frames();
            let (mut credited, mut moving) = (0, 0);
            for frame in tried {
                let exact = &stationary[frame.number as usize - 1];
                for (tile, &(pixels, credit)) in frame.tiles.iter().enumerate() {
                    if pixels > 0 {
                        assert!(
                            exact[tile] || !credit,
                            "{movement:?}: frame {}, tile {tile}",
                            frame.number
                        );
                        credited += u32::from(credit);
                        moving += u32::from(!exact[tile]);
                    }
                }
            }
            assert!(
                tried.len() > 100,
                "{movement:?}: the check runs while they move"
            );
            assert!(credited > 0, "{movement:?}");
            assert_eq!(moving > 0, movement != Movement::None, "{movement:?}");
            // At most the last frame waits for the detailed pass, because its end is not known.
            assert!(bounds.inconclusive_frames() <= 1, "{movement:?}");

            for (first, last) in stretches {
                for position in first..=last {
                    let index = usize::try_from(position).expect("a position");
                    parallel.replay(position, &frames[index]);
                }
            }
            let got = parallel.finish(None).expect("finish").expect("resolved");
            assert_eq!(got, expected, "{movement:?}");
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "unit + differential test for dense 160-stride probe_empty_gap and 1-frame fast-reject"
    )]
    fn dense_probe_empty_gap_finds_off_grid_gap_and_fast_rejects_one_frame() {
        use super::dense_probe_ends;
        use crate::analysis::{Offered, ParallelAnalyzer};
        use crate::rule_set::{ISO_9241_391, NHK_JBA_2020, OFCOM_ANNEX_1, TRACE_2024, WCAG_2_3_1};
        use std::sync::atomic::{AtomicUsize, Ordering};

        // Unit check on `dense_probe_ends`: stride 160 up to 2560, then 320, capped at 24.
        let ends = dense_probe_ends(1, 4_000, 1);
        assert_eq!(ends[0], 4_000);
        assert_eq!(ends[1], 3_840);
        assert_eq!(ends[2], 3_680);
        assert_eq!(ends[3], 3_520); // -480 (previously missed by fixed [0, 160, 640, 1440, 2560]!)
        assert_eq!(ends[9], 2_560); // -1440
        assert_eq!(ends[16], 1_440); // -2560
        assert_eq!(ends[17], 1_120); // -2880 (coarse 320 stride)
        assert!(ends.len() <= 24);
        assert!(ends.iter().all(|&p| p > 33));

        // Differential check: place the ONLY empty gap at `trial.0 - 480` (missed by old fixed
        // offsets `[0, 160, 640, 1440, 2560]`). Verify dense `probe_empty_gap` finds it, skips
        // decoding `0..200`, fast-rejects `-0`, `-160`, `-320` in 1 frame each, and matches direct.
        let all6 = [
            ITU_R_BT1702_3,
            OFCOM_ANNEX_1,
            ISO_9241_391,
            NHK_JBA_2020,
            WCAG_2_3_1,
            TRACE_2024,
        ];
        let width = 128_usize;
        let height = 64_usize;
        let stripe_patch = |pts: i64| {
            make_yuv8_test_frame(
                width,
                height,
                pts,
                |x, y| {
                    if x < 44 && y < 32 && (x / 4).is_multiple_of(2) {
                        220
                    } else {
                        24
                    }
                },
                128,
                128,
            )
        };
        let empty_frame = |pts: i64| {
            let level = u8::try_from(40 + (pts % 4)).expect("level");
            make_yuv8_test_frame(width, height, pts, |_, _| level, 128, 128)
        };
        // 960 frames:
        // - 0..200: sub-area stripes
        // - 200..255: EMPTY GAP covering `trial.0 - 480` (`~724 - 480 = 244`)!
        // - 255..720: continuous sub-area stripes (so `-0` checks `723` empty? Wait: keep `720..724`
        //   as stripes? No, `trial.0 = 724` has `newest = 723`, so keep stripes on `255..724` and
        //   make `pts = 723` (frame 724 = `trial.0`) non-repeating empty starting at `pts >= 724`!
        //   Wait: `pts` is 0-based so frame `k` is at `pts = k - 1`! Frame `724` is `pts = 723`!)
        //   Therefore:
        //   - `255..723`: stripes (frames 256..=723, so `newest = trial.0 - 1 = 723` IS striped!)
        //   - `723..860`: non-repeating empty frames (frame `724 = trial.0` is non-repeating!)
        //   - `860..920`: full-screen moving stripes triggering inconclusive stretch.
        let frames: Vec<Frame> = (0..960_i64)
            .map(|pts| {
                if (860..920).contains(&pts) {
                    let shift = usize::try_from((pts % 5) * 2).expect("shift");
                    make_yuv8_test_frame(
                        width,
                        height,
                        pts,
                        |x, _| {
                            if ((x + shift) / 4).is_multiple_of(2) {
                                24
                            } else {
                                220
                            }
                        },
                        128,
                        128,
                    )
                } else if (200..255).contains(&pts) || pts >= 723 {
                    empty_frame(pts)
                } else {
                    stripe_patch(pts)
                }
            })
            .collect();

        let format = *frames[0].format();
        let mut direct = Analyzer::new(&all6, ViewingCondition::Default, format).expect("direct");
        for frame in &frames {
            direct.push(frame).expect("direct push");
        }
        let expected = direct.finish().expect("direct finish");

        let mut parallel = ParallelAnalyzer::new(
            &all6,
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(8).expect("8 threads"),
            true,
            0,
        )
        .expect("parallel");
        parallel.set_pattern_workers(4);
        parallel
            .feed(|offer| {
                for (idx, frame) in frames.iter().enumerate() {
                    let next = frames.get(idx + 1).map(Frame::timestamp);
                    assert_eq!(offer(frame.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed");
        parallel.allow_retry();

        {
            let primary = parallel.primary_mut();
            primary.flush_async_pattern_bounds();
            primary.release_window();
            let fallback_restart = primary.restart_after_newest();
            let ledger = primary.ledger.as_deref_mut().expect("ledger");
            ledger.prune_settled_stretches();
            let stretch = ledger.stretches.first_mut().expect("stretch");
            let first_inconc = ledger
                .backlog
                .iter()
                .find(|e| e.number >= stretch.from && e.bounds.is_none())
                .map(|e| e.number)
                .expect("inconclusive");
            let t0 = first_inconc.saturating_sub(148).min(724);
            assert!(
                (700..=724).contains(&t0),
                "t0={t0} must place t0 - 480 inside empty gap 200..255"
            );
            let restart = stretch
                .restart
                .clone()
                .or_else(|| ledger.restart.as_ref().map(|(_, r)| Arc::clone(r)))
                .or(fallback_restart)
                .expect("restart");
            stretch.from = 1;
            stretch.restart = None;
            for slot in ledger.presence.iter_mut().take(t0 as usize) {
                *slot = 0;
            }
            stretch.trials.clear();
            stretch.trials.push((t0, restart));
        }

        let min_pos_seen = AtomicUsize::new(usize::MAX);
        let single_frame_probes = AtomicUsize::new(0);
        let handled = parallel.replay_parallel(
            None,
            4,
            || (),
            |(), first, last, _first_ts, need_frame, emit| {
                if first == last {
                    single_frame_probes.fetch_add(1, Ordering::Relaxed);
                }
                for pos in first..=last {
                    if need_frame(pos) {
                        min_pos_seen
                            .fetch_min(usize::try_from(pos).expect("pos"), Ordering::Relaxed);
                        let f = frames[usize::try_from(pos).expect("pos")].clone();
                        if !emit(pos, Some(f)) {
                            break;
                        }
                    } else if !emit(pos, None) {
                        break;
                    }
                }
            },
        );
        assert!(handled);
        assert!(
            single_frame_probes.load(Ordering::Relaxed) >= 4,
            "1-frame fast-reject must issue single-frame probe reads for -0, -160, -320, -480 (got {})",
            single_frame_probes.load(Ordering::Relaxed)
        );
        assert!(
            min_pos_seen.load(Ordering::Relaxed) >= 200,
            "dense -480 probe must skip decoding 0..200 (min_pos={})",
            min_pos_seen.load(Ordering::Relaxed)
        );
        let got = parallel.finish(None).expect("finish").expect("resolved");
        assert_eq!(
            got, expected,
            "dense -480 empty-gap probe must be 100% bit-exact with direct"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "unit + differential soundness tests for mid-stretch verified-restart splitting, repeated rejection, plateau rejection, and mid-stretch trial split"
    )]
    fn mid_stretch_splitting_verified_restart_soundness_and_trial_split_match_direct() {
        use super::{mid_stretch_probe_candidates, restart_window_start};
        use crate::analysis::{Offered, ParallelAnalyzer};
        use crate::rule_set::{ISO_9241_391, NHK_JBA_2020, OFCOM_ANNEX_1, TRACE_2024, WCAG_2_3_1};
        use std::sync::atomic::{AtomicUsize, Ordering};

        // Part 1: Unit checks on `mid_stretch_probe_candidates` and `restart_window_start`.
        let cands = mid_stretch_probe_candidates(103, 500, false);
        assert!(cands.len() <= 4, "Phase-0 cap must stay <= 4 candidates");
        assert_eq!(
            cands[0], 464,
            "starts at max_r - 36 when max_r not known empty"
        );
        assert_eq!(cands[1], 404, "then max_r - 96");
        assert_eq!(cands[2], 301, "then gap midpoint");
        assert!(cands.iter().all(|&r| (103..=500).contains(&r)));

        let cands_empty = mid_stretch_probe_candidates(103, 500, true);
        assert_eq!(cands_empty.len(), 4);
        assert_eq!(
            cands_empty[0], 500,
            "tries max_r first when already known empty"
        );
        assert_eq!(cands_empty[3], 301, "ends with gap midpoint");

        let all6 = [
            ITU_R_BT1702_3,
            OFCOM_ANNEX_1,
            ISO_9241_391,
            NHK_JBA_2020,
            WCAG_2_3_1,
            TRACE_2024,
        ];
        let width = 128_usize;
        let height = 64_usize;
        let sample_frame = make_yuv8_test_frame(width, height, 0, |_, _| 40, 128, 128);
        let format = *sample_frame.format();
        {
            let analyzer = Analyzer::new(&all6, ViewingCondition::Default, format).expect("new");
            let tb = TimeBase::new(1, 24).expect("24 fps");
            let mut tl = Timeline::new(tb);
            for n in 0..80_i64 {
                tl.push(n);
            }
            assert!(
                restart_window_start(&tl, &analyzer.patterns, 10).is_none(),
                "frame 10 at 24fps cannot satisfy MOTION_WINDOW = 1 s"
            );
            let ws = restart_window_start(&tl, &analyzer.patterns, 60)
                .expect("frame 60 at 24fps satisfies MOTION_WINDOW");
            assert!(ws < tl.oldest_within(60, crate::pattern::MOTION_WINDOW));
        }

        // Helper that merges all stretches into ONE giant stretch with `presence = 0` (simulating
        // Pass-1 sampling blindness), runs `replay_parallel`, asserts 100% bit-exact parity with
        // direct `Analyzer`, and returns `(decoded_frames, min_skipped_gap_frames)`.
        let run_merged_stretch_case =
            |frames: &[Frame], gap_check_lo: usize, gap_check_hi: usize| -> (usize, usize) {
                let mut direct =
                    Analyzer::new(&all6, ViewingCondition::Default, format).expect("direct");
                for frame in frames {
                    direct.push(frame).expect("direct push");
                }
                let expected = direct.finish().expect("direct finish");

                let mut parallel = ParallelAnalyzer::new(
                    &all6,
                    ViewingCondition::Default,
                    format,
                    NonZeroUsize::new(8).expect("8 threads"),
                    true,
                    0,
                )
                .expect("parallel");
                parallel.set_pattern_workers(4);
                parallel
                    .feed(|offer| {
                        for (idx, frame) in frames.iter().enumerate() {
                            let next = frames.get(idx + 1).map(Frame::timestamp);
                            assert_eq!(offer(frame.clone(), next).unwrap(), Offered::Analysed);
                        }
                    })
                    .expect("feed");
                parallel.allow_retry();

                {
                    let primary = parallel.primary_mut();
                    primary.flush_async_pattern_bounds();
                    primary.release_window();
                    let ledger = primary.ledger.as_deref_mut().expect("ledger");
                    ledger.prune_settled_stretches();
                    assert!(
                        !ledger.stretches.is_empty(),
                        "fixture must produce at least one stretch"
                    );
                    let last_inconc = ledger
                        .stretches
                        .last()
                        .expect("non-empty")
                        .last_inconclusive;
                    ledger.stretches.clear();
                    ledger.stretches.push(Stretch {
                        from: 1,
                        restart: None,
                        last_inconclusive: last_inconc,
                        trials: Vec::new(),
                        read: None,
                        window_skipped: false,
                    });
                    ledger.presence.fill(0);
                }

                let decoded = AtomicUsize::new(0);
                let gap_decoded = AtomicUsize::new(0);
                let handled = parallel.replay_parallel(
                    None,
                    4,
                    || (),
                    |(), first, last, _first_ts, need_frame, emit| {
                        for pos in first..=last {
                            if need_frame(pos) {
                                let p = usize::try_from(pos).expect("pos");
                                decoded.fetch_add(1, Ordering::Relaxed);
                                if (gap_check_lo..gap_check_hi).contains(&p) {
                                    gap_decoded.fetch_add(1, Ordering::Relaxed);
                                }
                                let f = frames[p].clone();
                                if !emit(pos, Some(f)) {
                                    break;
                                }
                            } else if !emit(pos, None) {
                                break;
                            }
                        }
                    },
                );
                assert!(handled);
                let got = parallel.finish(None).expect("finish").expect("resolved");
                assert_eq!(
                    got, expected,
                    "mid-stretch split replay must be 100% bit-exact with direct"
                );
                (
                    decoded.load(Ordering::Relaxed),
                    gap_decoded.load(Ordering::Relaxed),
                )
            };

        // Sub-case A: Verified restart split across a 280-frame clean non-repeating empty gap.
        let moving_stripes = |pts: i64| {
            let shift = usize::try_from((pts % 6) * 2).expect("shift");
            make_yuv8_test_frame(
                width,
                height,
                pts,
                |x, _| {
                    if ((x + shift) / 4).is_multiple_of(2) {
                        24
                    } else {
                        220
                    }
                },
                128,
                128,
            )
        };
        let case_clean_gap: Vec<Frame> = (0..460_i64)
            .map(|pts| {
                if (10..58).contains(&pts) || (360..415).contains(&pts) {
                    moving_stripes(pts)
                } else {
                    let level = u8::try_from(40 + (pts % 5) * 2).expect("level");
                    make_yuv8_test_frame(width, height, pts, |_, _| level, 128, 128)
                }
            })
            .collect();
        let (dec_clean, gap_dec_clean) = run_merged_stretch_case(&case_clean_gap, 80, 290);
        assert!(
            gap_dec_clean == 0,
            "verified mid-stretch split must completely skip intermediate gap 80..290 (decoded {gap_dec_clean}, total={dec_clean})"
        );

        // Sub-case B (Soundness): Identical repeating empty frames in the gap MUST be rejected
        // by `!repeated` (`frame_matches_any_group_luminance`), so the stretch stays unsplit and
        // matches direct 100% bit-exact.
        let case_repeated_gap: Vec<Frame> = (0..460_i64)
            .map(|pts| {
                if (10..58).contains(&pts) || (360..415).contains(&pts) {
                    moving_stripes(pts)
                } else {
                    // Constant luminance on every frame -> `same_luminance_as_before == true`!
                    make_yuv8_test_frame(width, height, pts, |_, _| 40, 128, 128)
                }
            })
            .collect();
        let (_, gap_dec_rep) = run_merged_stretch_case(&case_repeated_gap, 80, 290);
        assert!(
            gap_dec_rep >= 200,
            "repeated-frame gap must NOT split on a repeated frame (gap_dec={gap_dec_rep})"
        );

        // Sub-case C (Soundness): Empty frames (`has_any_pattern_pixel == false`) that FAIL
        // `clears_plateau` (a single 1-pixel-tall row of alternating dark/bright plateaus ->
        // too thin to form any 2D pattern pixel, yet `clears_plateau_slice` returns `false`!)
        // MUST be rejected as verified restarts and match direct 100% bit-exact.
        let case_plateau_gap: Vec<Frame> = (0..460_i64)
            .map(|pts| {
                if (10..58).contains(&pts) || (360..415).contains(&pts) {
                    moving_stripes(pts)
                } else {
                    // Single 1-pixel-tall row of alternating 4px dark/bright flat plateaus,
                    // shifted by `pts % 4` so `!repeated`, 0 pattern pixels, yet `!clears_plateau`!
                    let row_y = 30 + usize::try_from(pts % 4).expect("shift");
                    make_yuv8_test_frame(
                        width,
                        height,
                        pts,
                        |x, y| {
                            if y == row_y && (x / 4).is_multiple_of(2) {
                                220
                            } else {
                                24
                            }
                        },
                        128,
                        128,
                    )
                }
            })
            .collect();
        let (_, gap_dec_plat) = run_merged_stretch_case(&case_plateau_gap, 80, 290);
        assert!(
            gap_dec_plat >= 200,
            "plateau-failing gap must NOT falsely split as verified restart (gap_dec={gap_dec_plat})"
        );

        // Sub-case D: Long (>= 500f) gap where all frames are empty of pattern pixels, yet a
        // 1-frame burst every 16 frames breaks the 1.0 s MOTION_WINDOW restart invariant (no
        // verified restart!), while still allowing a mid-stretch Trial split to settle cleanly
        // on the second burst and match direct 100% bit-exact.
        let case_trial_split: Vec<Frame> = (0..780_i64)
            .map(|pts| {
                if (10..58).contains(&pts) || (680..735).contains(&pts) {
                    moving_stripes(pts)
                } else if (60..540).contains(&pts) && pts % 20 == 0 {
                    // Periodic 1-frame sub-area stripe pulse breaks 1.0 s MOTION_WINDOW empty streak.
                    make_yuv8_test_frame(
                        width,
                        height,
                        pts,
                        |x, y| {
                            if x < 44 && y < 32 && (x / 4).is_multiple_of(2) {
                                220
                            } else {
                                24
                            }
                        },
                        128,
                        128,
                    )
                } else {
                    let level = u8::try_from(40 + (pts % 5) * 2).expect("level");
                    make_yuv8_test_frame(width, height, pts, |_, _| level, 128, 128)
                }
            })
            .collect();
        let _ = run_merged_stretch_case(&case_trial_split, 100, 500);
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "differential test simulating idx=6 active pattern across trial.0..deadline to verify Smart Trial Selection eliminates wasted retry"
    )]
    fn smart_trial_selection_skips_doomed_short_trial_when_pattern_active() {
        use crate::analysis::{Offered, ParallelAnalyzer};
        use crate::rule_set::{ISO_9241_391, NHK_JBA_2020, OFCOM_ANNEX_1, TRACE_2024, WCAG_2_3_1};
        use std::sync::atomic::{AtomicUsize, Ordering};

        let all6 = [
            ITU_R_BT1702_3,
            OFCOM_ANNEX_1,
            ISO_9241_391,
            NHK_JBA_2020,
            WCAG_2_3_1,
            TRACE_2024,
        ];
        let width = 128_usize;
        let height = 64_usize;

        // Simulate `idx=6` (~600f stretch with continuous sub-area moving stripes across
        // `0..530` covering both `trial.0 - 1` and `mid`, followed by full-screen moving stripes
        // at `530..585`, and a single `dist = 132` trial!).
        // Without Smart Trial Selection, `dist=132` decodes ~410f pretrial + fails `history_settled`
        // + retries all ~600f (`dec_f ~ 1,000+`). With Smart Trial Selection, it witnesses `mid`
        // (1 frame), sees the pattern is still active, skips the doomed trial, and runs `full_first`
        // directly (`dec_f ~ 600` with 0 retries!).
        let frames: Vec<Frame> = (0..600_i64)
            .map(|pts| {
                if (530..585).contains(&pts) {
                    let shift = usize::try_from((pts % 6) * 2).expect("shift");
                    make_yuv8_test_frame(
                        width,
                        height,
                        pts,
                        |x, _| {
                            if ((x + shift) / 4).is_multiple_of(2) {
                                24
                            } else {
                                220
                            }
                        },
                        128,
                        128,
                    )
                } else {
                    let shift = usize::try_from((pts % 6) * 2).expect("shift");
                    make_yuv8_test_frame(
                        width,
                        height,
                        pts,
                        |x, y| {
                            if x < 44 && y < 32 && ((x + shift) / 4).is_multiple_of(2) {
                                220
                            } else {
                                24
                            }
                        },
                        128,
                        128,
                    )
                }
            })
            .collect();

        let format = *frames[0].format();
        let mut direct = Analyzer::new(&all6, ViewingCondition::Default, format).expect("direct");
        for frame in &frames {
            direct.push(frame).expect("direct push");
        }
        let expected = direct.finish().expect("direct finish");

        let mut parallel = ParallelAnalyzer::new(
            &all6,
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(8).expect("8 threads"),
            true,
            0,
        )
        .expect("parallel");
        parallel.set_pattern_workers(4);
        parallel
            .feed(|offer| {
                for (idx, frame) in frames.iter().enumerate() {
                    let next = frames.get(idx + 1).map(Frame::timestamp);
                    assert_eq!(offer(frame.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed");
        parallel.allow_retry();

        {
            let primary = parallel.primary_mut();
            primary.flush_async_pattern_bounds();
            primary.release_window();
            let fallback_restart = primary.restart_after_newest();
            let ledger = primary.ledger.as_deref_mut().expect("ledger");
            ledger.prune_settled_stretches();
            let stretch = ledger.stretches.first_mut().expect("stretch");
            let first_inconc = ledger
                .backlog
                .iter()
                .find(|e| e.number >= stretch.from && e.bounds.is_none())
                .map(|e| e.number)
                .expect("inconclusive");
            let t0 = first_inconc.saturating_sub(132);
            assert!(t0 >= 380, "t0={t0} must sit >= 200f into stretch");
            let restart = stretch
                .restart
                .clone()
                .or_else(|| ledger.restart.as_ref().map(|(_, r)| Arc::clone(r)))
                .or(fallback_restart)
                .expect("restart");
            stretch.from = 1;
            stretch.restart = None;
            ledger.presence.fill(0);
            stretch.trials.clear();
            stretch.trials.push((t0, restart));
        }

        let decoded_frames = AtomicUsize::new(0);
        let handled = parallel.replay_parallel(
            None,
            4,
            || (),
            |(), first, last, _first_ts, need_frame, emit| {
                for pos in first..=last {
                    if need_frame(pos) {
                        decoded_frames.fetch_add(1, Ordering::Relaxed);
                        let f = frames[usize::try_from(pos).expect("pos")].clone();
                        if !emit(pos, Some(f)) {
                            break;
                        }
                    } else if !emit(pos, None) {
                        break;
                    }
                }
            },
        );
        assert!(handled);
        let dec = decoded_frames.load(Ordering::Relaxed);
        assert!(
            dec < 660,
            "Smart Trial Selection must skip doomed dist=132 trial instead of retrying (decoded {dec} frames)"
        );
        let got = parallel.finish(None).expect("finish").expect("resolved");
        assert_eq!(
            got, expected,
            "Smart Trial Selection must be 100% bit-exact with direct"
        );
    }

    fn all_six() -> [RuleSet; 6] {
        use crate::rule_set::{ISO_9241_391, NHK_JBA_2020, OFCOM_ANNEX_1, TRACE_2024, WCAG_2_3_1};
        [
            ITU_R_BT1702_3,
            OFCOM_ANNEX_1,
            ISO_9241_391,
            NHK_JBA_2020,
            WCAG_2_3_1,
            TRACE_2024,
        ]
    }

    /// Two bursts of moving stripes with a gap between them that a replay tries to skip.
    fn two_bursts_around_a_gap() -> Vec<Frame> {
        let width = 128_usize;
        let height = 64_usize;
        let moving_stripes = |pts: i64| {
            let shift = usize::try_from((pts % 6) * 2).expect("shift");
            make_yuv8_test_frame(
                width,
                height,
                pts,
                |x, _| {
                    if ((x + shift) / 4).is_multiple_of(2) {
                        24
                    } else {
                        220
                    }
                },
                128,
                128,
            )
        };
        // Burst 1 at 300..355 (so prefix_cost = 355 - 1 = 354 > gap_len / 2 = 260!),
        // gap 355..875 (~520f >= 500), Burst 2 at 875..930. Periodic sub-area pulse every 20f
        // across 360..730 blocks verified restart in the early gap, while 730..875 is clean for
        // the dist=132 mid-trial!
        (0..950_i64)
            .map(|pts| {
                if (300..355).contains(&pts) || (875..930).contains(&pts) {
                    moving_stripes(pts)
                } else if (360..730).contains(&pts) && pts % 20 == 0 {
                    make_yuv8_test_frame(
                        width,
                        height,
                        pts,
                        |x, y| {
                            if x < 44 && y < 32 && (x / 4).is_multiple_of(2) {
                                220
                            } else {
                                24
                            }
                        },
                        128,
                        128,
                    )
                } else {
                    // Constant frame in gap blocks verified-restart `!repeated` check, forcing
                    // `allow_mid_trial` at `gap_len >= 500` to handle the split!
                    make_yuv8_test_frame(width, height, pts, |_, _| 40, 128, 128)
                }
            })
            .collect()
    }

    /// The analysis of `frames` on 8 threads after the first pass, with everything left to replay in
    /// one stretch.
    fn replay_of_one_stretch(frames: &[Frame]) -> ParallelAnalyzer {
        use crate::analysis::Offered;
        let format = *frames[0].format();
        let mut parallel = ParallelAnalyzer::new(
            &all_six(),
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(8).expect("8 threads"),
            true,
            0,
        )
        .expect("parallel");
        parallel.set_pattern_workers(4);
        parallel
            .feed(|offer| {
                for (idx, frame) in frames.iter().enumerate() {
                    let next = frames.get(idx + 1).map(Frame::timestamp);
                    assert_eq!(offer(frame.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed");
        parallel.allow_retry();
        {
            let primary = parallel.primary_mut();
            primary.flush_async_pattern_bounds();
            primary.release_window();
            let ledger = primary.ledger.as_deref_mut().expect("ledger");
            ledger.prune_settled_stretches();
            let last_inconc = ledger
                .stretches
                .last()
                .expect("non-empty")
                .last_inconclusive;
            ledger.stretches.clear();
            ledger.stretches.push(Stretch {
                from: 1,
                restart: None,
                last_inconclusive: last_inconc,
                trials: Vec::new(),
                read: None,
                window_skipped: false,
            });
            ledger.presence.fill(0);
        }
        parallel
    }

    /// Every frame a worker collects for a batch takes memory for its planes, its brightness and its
    /// maps, so the size of a batch decides the memory of the replay.
    #[test]
    fn the_replay_never_holds_more_batches_than_three_workers_do() {
        // Workers, threads of each and photometric models on 24 threads, and the batches of each.
        for (active, threads, models, expected) in [
            (3, 8, 2, 2),
            (2, 12, 2, 3),
            (1, 24, 2, 6),
            (1, 24, 1, 6),
            (1, 12, 2, 4),
            (1, 8, 2, 3),
            (1, 4, 2, 2),
            (1, 1, 2, 2),
            (4, 6, 2, 2),
        ] {
            let batches = batches_at_once(active, threads, models);
            assert_eq!(batches, expected, "{active} x {threads}, {models} models");
            assert!(active > 3 || active * batches <= 6);
        }
    }

    #[test]
    fn a_replay_worker_reads_on_while_it_measures_and_holds_no_more_than_its_batches() {
        let frames: Vec<Frame> = (0..120_i64)
            .map(|pts| {
                let shift = usize::try_from((pts % 6) * 2).expect("shift");
                let stripes = (10..62).contains(&pts);
                let level = |x: usize, _| match ((x + shift) / 4).is_multiple_of(2) {
                    _ if !stripes => 40,
                    true => 24,
                    false => 220,
                };
                make_yuv8_test_frame(128, 64, pts, level, 128, 128)
            })
            .collect();
        let mut direct = Analyzer::new(&all_six(), ViewingCondition::Default, *frames[0].format())
            .expect("direct");
        for frame in &frames {
            direct.push(frame).expect("direct push");
        }
        let expected = direct.finish().expect("direct finish");

        let mut parallel = replay_of_one_stretch(&frames);
        let read = AtomicUsize::new(0);
        let most_kept = AtomicUsize::new(0);
        let handled = parallel.replay_parallel(
            None,
            2,
            || (),
            |(), first, last, _first_ts, _need_frame, emit| {
                let pool = PlanePool::new();
                for pos in first..=last {
                    let frame = frames[usize::try_from(pos).expect("pos")].clone();
                    read.fetch_add(1, Ordering::Relaxed);
                    if !emit(pos, Some(frame.returning_to(&pool))) {
                        break;
                    }
                    most_kept.fetch_max(pool.frames_out(), Ordering::Relaxed);
                }
            },
        );
        assert!(handled);
        assert!(read.into_inner() > 50, "the stripes are replayed");
        // All batches but one are being measured, and one frame waits for the next one.
        let measured = (batches_at_once(1, 8, 2) - 1) * REPLAY_BATCH_FRAMES;
        let most_kept = most_kept.into_inner();
        assert!(
            (2..=measured + 1).contains(&most_kept),
            "{most_kept} frames held"
        );
        let got = parallel.finish(None).expect("finish").expect("resolved");
        assert_eq!(got, expected);
    }

    #[test]
    fn wave_r1_mid_trial_500_phase0_filter_and_lpt_order_match_direct() {
        use super::{estimated_pipe_frames, gap_has_long_probe_run};

        // 1. LPT sort key launches heavy active-tail stretch (`idx=10`) ahead of long-pretrial
        //    short-tail stretch (`idx=4`) even though `idx=4` has a larger raw span.
        let est_idx4 = estimated_pipe_frames(4_200, 100, 4_407, true);
        let est_idx10 = estimated_pipe_frames(156_200, 155_963, 158_398, true);
        assert!(
            est_idx10 > est_idx4,
            "heavy pipe tail idx=10 ({est_idx10}) must rank ahead of pretrial-heavy idx=4 ({est_idx4})"
        );
        let est_no_trial = estimated_pipe_frames(500, 100, 1_500, false);
        assert_eq!(est_no_trial, 1_401);

        // 2. Phase-0 gap filter skips gaps where Pass-1 witnessed non-empty frames every 16 frames
        //    and keeps gaps with >= 48 consecutive unknown/empty frames.
        let all6 = all_six();
        let width = 128_usize;
        let height = 64_usize;
        let sample = make_yuv8_test_frame(width, height, 0, |_, _| 40, 128, 128);
        let format = *sample.format();
        let analyzer = Analyzer::new(&all6, ViewingCondition::Default, format).expect("analyzer");
        let mut dense_witnessed = vec![0_u16; 600];
        for k in (100..500).step_by(16) {
            dense_witnessed[k] = 2; // stage 0 known non-empty
        }
        assert!(
            !gap_has_long_probe_run(&dense_witnessed, &analyzer.patterns, 100, 500, 48),
            "gap witnessed non-empty every 16 frames must skip Phase-0 probing"
        );
        let mut sparse_gap = vec![0_u16; 600];
        sparse_gap[150] = 2;
        assert!(
            gap_has_long_probe_run(&sparse_gap, &analyzer.patterns, 100, 500, 48),
            "gap with >= 48 consecutive unknown/empty frames must remain eligible for Phase-0 probing"
        );

        // 3. Differential test: mid-trial split on a `gap_len ~ 520` gap (`>= 500`) where
        //    `prefix_cost (~354) > gap_len / 2 (~260)` AND periodic sub-area pulses break verified
        //    restarts in the first half of the gap. Must split via `allow_mid_trial`, skip decoding
        //    the early gap frames, and match direct `Analyzer` 100% bit-exact.
        let frames = two_bursts_around_a_gap();

        let mut direct = Analyzer::new(&all6, ViewingCondition::Default, format).expect("direct");
        for frame in &frames {
            direct.push(frame).expect("direct push");
        }
        let expected = direct.finish().expect("direct finish");

        let mut parallel = replay_of_one_stretch(&frames);

        let decoded = AtomicUsize::new(0);
        let handled = parallel.replay_parallel(
            None,
            4,
            || (),
            |(), first, last, _first_ts, need_frame, emit| {
                for pos in first..=last {
                    if need_frame(pos) {
                        decoded.fetch_add(1, Ordering::Relaxed);
                        let f = frames[usize::try_from(pos).expect("pos")].clone();
                        if !emit(pos, Some(f)) {
                            break;
                        }
                    } else if !emit(pos, None) {
                        break;
                    }
                }
            },
        );
        assert!(handled);
        let splits_made = parallel
            .primary_mut()
            .ledger
            .as_deref()
            .map_or(0, |l| l.last_par_splits);
        assert!(
            splits_made > 0,
            "allow_mid_trial must split gap>=500 even when prefix_cost > gap_len/2"
        );
        let got = parallel.finish(None).expect("finish").expect("resolved");
        assert_eq!(
            got, expected,
            "Wave R1 mid-trial 500f split must match direct Analyzer 100% bit-exact"
        );
    }

    /// The words with which `replay` panics on `replay_of_one_stretch`. Fails when it still runs
    /// after a minute, and leaves its thread behind then, so that threads that wait for ever can't
    /// hold up the test run.
    fn panic_of(replay: impl FnOnce(&mut ParallelAnalyzer) + Send + 'static) -> String {
        let (ready, starts) = mpsc::channel();
        let (sender, ended) = mpsc::channel();
        thread::spawn(move || {
            let mut parallel = replay_of_one_stretch(&two_bursts_around_a_gap());
            ready.send(()).expect("the test listens");
            let replay = std::panic::AssertUnwindSafe(|| replay(&mut parallel));
            let _ = sender.send(std::panic::catch_unwind(replay));
        });
        starts.recv().expect("the first pass ends");
        let panic = ended
            .recv_timeout(Duration::from_secs(60))
            .expect("the replay waits for a thread that panicked")
            .expect_err("the panic of a thread must reach the caller");
        (*panic.downcast::<&str>().expect("the panic's own words")).to_owned()
    }

    /// `wave_r1_mid_trial_500_phase0_filter_and_lpt_order_match_direct` shows that a replay of the
    /// same frames probes the gap. One worker has the gap, so the other one has nothing to probe and
    /// waits.
    #[test]
    fn a_panic_during_a_probe_ends_the_replay() {
        let words = panic_of(|parallel| {
            parallel.replay_parallel(
                None,
                4,
                || (),
                |(), _, _, _, _, _| panic!("a mistake in the reader"),
            );
        });
        assert_eq!(words, "a mistake in the reader");
    }

    #[test]
    fn a_panic_while_one_worker_opens_its_reader_ends_the_replay() {
        let words = panic_of(|parallel| {
            let opened = AtomicUsize::new(0);
            parallel.replay_parallel(
                None,
                4,
                || {
                    let before = opened.fetch_add(1, Ordering::Relaxed);
                    assert!(before == 0, "a mistake in the second reader");
                },
                |(), _, _, _, _, _| {},
            );
        });
        assert_eq!(words, "a mistake in the second reader");
    }

    #[test]
    #[expect(
        clippy::similar_names,
        reason = "parallel worker pool slots (worker_a/b/c, act_a/b/c, sel_c1) mirror the slot indices"
    )]
    fn wave_178_graduated_half_pool_slot_lease_upgrade_and_panic_release() {
        use super::{HalfPoolSlots, WorkerBands};
        use std::panic::{AssertUnwindSafe, catch_unwind};
        use std::sync::atomic::{AtomicUsize, Ordering};

        let width = 128_usize;
        let shared = Arc::new(
            Bands::with_threads(width, NonZeroUsize::new(8).expect("8t")).expect("shared"),
        );
        let worker_a_base = Arc::new(
            Bands::with_threads(width, NonZeroUsize::new(2).expect("2t")).expect("worker_a"),
        );
        let worker_b_base = Arc::new(
            Bands::with_threads(width, NonZeroUsize::new(2).expect("2t")).expect("worker_b"),
        );
        let worker_c_base = Arc::new(
            Bands::with_threads(width, NonZeroUsize::new(2).expect("2t")).expect("worker_c"),
        );
        let active = AtomicUsize::new(4);
        let slots = HalfPoolSlots::new(width, 4);

        let wb_a = WorkerBands::new(Arc::clone(&worker_a_base), &shared, &active, Some(&slots));
        let wb_b = WorkerBands::new(Arc::clone(&worker_b_base), &shared, &active, Some(&slots));
        let wb_c = WorkerBands::new(Arc::clone(&worker_c_base), &shared, &active, Some(&slots));

        // `active == 4` and `active == 3` stay on isolated 2-thread worker pools with 0 slots claimed.
        let (sel_a4, act_a4) = wb_a.select();
        assert_eq!(act_a4, 4);
        assert!(Arc::ptr_eq(&sel_a4, &worker_a_base));
        assert_eq!(slots.claimed.load(Ordering::Acquire), 0);

        active.store(3, Ordering::Release);
        let (sel_a3, act_a3) = wb_a.select();
        assert_eq!(act_a3, 3);
        assert!(Arc::ptr_eq(&sel_a3, &worker_a_base));
        assert_eq!(slots.claimed.load(Ordering::Acquire), 0);

        // `active == 2`: two workers claim DISJOINT 4-thread half-pools; a 3rd falls back cleanly.
        active.store(2, Ordering::Release);
        let (half_a, act_a2) = wb_a.select();
        let (half_b, act_b2) = wb_b.select();
        assert_eq!(act_a2, 2);
        assert_eq!(act_b2, 2);
        assert_eq!(half_a.thread_count(), 4);
        assert_eq!(half_b.thread_count(), 4);
        assert!(
            !Arc::ptr_eq(&half_a, &half_b),
            "two active workers at active==2 must never share the same half-pool"
        );
        assert_eq!(slots.claimed.load(Ordering::Acquire), 0b11);

        // Repeated selection keeps the same leased slot (no churn).
        let (half_a_again, _) = wb_a.select();
        assert!(Arc::ptr_eq(&half_a, &half_a_again));

        // 3rd worker sees both slots occupied and falls back to its own worker pool without deadlock.
        let (fallback_c, _) = wb_c.select();
        assert!(Arc::ptr_eq(&fallback_c, &worker_c_base));

        // Dropping a WorkerBands during unwind (panic) releases its slot bit immediately.
        let panicked = catch_unwind(AssertUnwindSafe(|| {
            let _moved = wb_a;
            panic!("simulated worker panic while holding half-pool lease");
        }));
        assert!(panicked.is_err());
        assert_eq!(slots.claimed.load(Ordering::Acquire), 0b10);

        // Worker C can now claim the released slot 0 and reuse the initialized pool.
        let (half_c, _) = wb_c.select();
        assert!(Arc::ptr_eq(&half_c, &half_a));
        assert_eq!(slots.claimed.load(Ordering::Acquire), 0b11);

        // Upgrading to `active == 1` switches to `shared` (8t) AND releases the half-pool lease.
        drop(wb_b);
        assert_eq!(slots.claimed.load(Ordering::Acquire), 0b01);
        active.store(1, Ordering::Release);
        let (sel_c1, act_c1) = wb_c.select();
        assert_eq!(act_c1, 1);
        assert!(Arc::ptr_eq(&sel_c1, &shared));
        assert_eq!(
            slots.claimed.load(Ordering::Acquire),
            0,
            "upgrading to shared_bands at active==1 must release the half-pool slot"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "end-to-end replay parity test for trial resync and history-only unknown gaps"
    )]
    fn wave_178_trial_resync_and_history_only_unknown_gap_match_direct() {
        use crate::analysis::Offered;
        use crate::analysis::parallel::ParallelAnalyzer;
        use crate::rule_set::{ITU_R_BT1702_3, NHK_JBA_2020};
        use std::sync::atomic::{AtomicUsize, Ordering};

        let width = 128_usize;
        let height = 96_usize;
        let sample = make_yuv8_test_frame(width, height, 0, |_, _| 24, 128, 128);
        let format = *sample.format();
        let rules = [ITU_R_BT1702_3, NHK_JBA_2020];

        // 1. Verify expired pre-trial `trial.latest` no longer blocks `try_resync_pattern_peers`
        //    at `tfrom - 1` when ITU had an expired pattern and NHK did not.
        let mut tl = Timeline::new(TimeBase::new(1, 30).expect("30 fps"));
        for pts in 0_i64..60 {
            tl.push(pts);
        }
        let bands = Arc::new(Bands::new(width));
        let fresh = Analyzer::new_patterns_only(
            &rules,
            ViewingCondition::Default,
            format,
            Arc::clone(&bands),
        )
        .expect("fresh");
        // Detach NHK from ITU stand-in to mirror a bright-video Restart snapshot.
        let restart = Arc::new(Restart {
            photometries: fresh
                .photometries
                .iter()
                .map(super::super::stages::PhotometryStage::video_wide)
                .collect(),
            ever_non_grey: false,
            stages: vec![(false, false), (true, false)],
        });
        let trial_from = 40_u32;
        let mut trial_pass = super::fresh_pattern_pass_at(
            &rules,
            ViewingCondition::Default,
            format,
            &tl,
            1,
            None,
            Some(&(trial_from, restart)),
            bands,
        )
        .expect("trial pass");
        assert!(trial_pass.patterns[1].detector.is_some());
        assert!(!trial_pass.patterns[1].synced_with_peer);
        assert!(!trial_pass.patterns[1].synced_motion_with_peer);
        // Simulate pre-trial 1..40 where stage 0 (ITU) saw a bright pattern at frame 10 that
        // expires well before frame 39 (`time_on_screen` = 0.5 s = 15 frames), while stage 1 (NHK)
        // saw empty on all frames 1..40.
        for n in 1..trial_from {
            for (i, stage) in trial_pass.patterns.iter_mut().enumerate() {
                if let Some(d) = stage.detector.as_mut() {
                    let mapped = i == 0 && n == 10;
                    let photo = &trial_pass.photometries[stage.key.photometry];
                    d.advance_reference(
                        n,
                        Ok(mapped),
                        &tl,
                        &trial_pass.bands,
                        &mut trial_pass.pattern_staging,
                        &photo.photometer,
                    );
                }
            }
        }
        trial_pass.try_resync_pattern_peers();
        assert!(
            trial_pass.patterns[1].synced_with_peer,
            "expired pre-trial latest must not block synced_with_peer activation at trial entry"
        );
        assert!(
            trial_pass.patterns[1].synced_motion_with_peer,
            "expired pre-trial latest must not block synced_motion_with_peer activation at trial entry"
        );

        // 2. Multi-burst parallel replay with `presence_bits == 0` unknown `history_only` gaps
        //    containing incoherent noise + bright non-periodic specular edges + coherent stripes
        //    must match direct `Analyzer::push` 100% bit-exact under 4 workers / 8 threads.
        let moving_stripes = |pts: i64| {
            let shift = usize::try_from((pts % 6) * 2).expect("shift");
            make_yuv8_test_frame(
                width,
                height,
                pts,
                |x, y| {
                    if y < 8 {
                        // Bright 218->235 specular step triggers `within_disagrees && !pair_identical`.
                        if x < 64 { 218 } else { 235 }
                    } else if ((x + shift) / 4).is_multiple_of(2) {
                        155
                    } else {
                        16
                    }
                },
                128,
                128,
            )
        };
        let incoherent_noise = |pts: i64| {
            let phase = usize::try_from(pts % 3).expect("phase");
            make_yuv8_test_frame(
                width,
                height,
                pts,
                |x, y| {
                    // Fine incoherent speckle + bright step that triggers `rm_q_has_any_strong_cand`
                    // on `history_only` gap frames with `presence_bits == 0` (pruned to ElidedEmpty).
                    if y < 24 && x < 96 && ((x + y + phase) / 2).is_multiple_of(2) {
                        if x < 48 { 235 } else { 155 }
                    } else if y < 8 {
                        218
                    } else {
                        16
                    }
                },
                128,
                128,
            )
        };
        let frames: Vec<Frame> = (0..220_i64)
            .map(|pts| {
                if (10..55).contains(&pts) || (140..195).contains(&pts) {
                    moving_stripes(pts)
                } else if (55..140).contains(&pts) {
                    if pts % 25 == 0 {
                        moving_stripes(pts)
                    } else {
                        incoherent_noise(pts)
                    }
                } else {
                    make_yuv8_test_frame(width, height, pts, |_, _| 24, 128, 128)
                }
            })
            .collect();

        let mut direct = Analyzer::new(&rules, ViewingCondition::Default, format).expect("direct");
        for frame in &frames {
            direct.push(frame).expect("direct push");
        }
        let expected = direct.finish().expect("direct finish");

        let mut parallel = ParallelAnalyzer::new(
            &rules,
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(8).expect("8 threads"),
            true,
            0,
        )
        .expect("parallel");
        parallel.set_pattern_workers(4);
        parallel
            .feed(|offer| {
                for (idx, frame) in frames.iter().enumerate() {
                    let next = frames.get(idx + 1).map(Frame::timestamp);
                    assert_eq!(offer(frame.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed");
        parallel.allow_retry();
        {
            let primary = parallel.primary_mut();
            primary.flush_async_pattern_bounds();
            primary.release_window();
            let ledger = primary.ledger.as_deref_mut().expect("ledger");
            ledger.prune_settled_stretches();
            // Force unknown presence (`presence_bits == 0`) across the entire stretch so every
            // `history_only` gap frame exercises our `PresenceOnly` elision path!
            ledger.presence.fill(0);
        }

        let decoded = AtomicUsize::new(0);
        let handled = parallel.replay_parallel(
            None,
            4,
            || (),
            |(), first, last, _first_ts, need_frame, emit| {
                for pos in first..=last {
                    if need_frame(pos) {
                        decoded.fetch_add(1, Ordering::Relaxed);
                        let f = frames[usize::try_from(pos).expect("pos")].clone();
                        if !emit(pos, Some(f)) {
                            break;
                        }
                    } else if !emit(pos, None) {
                        break;
                    }
                }
            },
        );
        assert!(handled);
        assert!(decoded.load(Ordering::Relaxed) > 0);
        let got = parallel.finish(None).expect("finish").expect("resolved");
        assert_eq!(
            got, expected,
            "Wave 178 trial resync + post-map sync + history_only PresenceOnly elision must match direct bit-exact"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "Wave 188 end-to-end test covering 392f gap split with early NHK burst + 209 clean frames and continuous-active refusal with 0 retries"
    )]
    fn wave188_safe_mid_stretch_split_260_to_499_gaps_zero_retries() {
        use super::mid_stretch_probe_candidates_for_gap;
        use crate::analysis::{Offered, ParallelAnalyzer};
        use crate::rule_set::{ISO_9241_391, NHK_JBA_2020, OFCOM_ANNEX_1, TRACE_2024, WCAG_2_3_1};
        use std::sync::atomic::{AtomicUsize, Ordering};

        // 1. Unit check on `mid_stretch_probe_candidates_for_gap`:
        //    - For `gap_len >= 260`, covers last-third offsets (`-36`, `-80`, `-131`, `-140`) + mid
        //      up to 6 candidates and skips known dirty windows.
        let cands = mid_stretch_probe_candidates_for_gap(103, 495, 392, false, |_| true);
        assert_eq!(cands.len(), 6);
        assert_eq!(cands[0], 459); // max_r - 36
        assert_eq!(cands[1], 415); // max_r - 80
        assert_eq!(cands[2], 364); // max_r - 131 == n_next - 132
        assert_eq!(cands[3], 355); // max_r - 140
        assert_eq!(cands[4], 299); // mid
        let filtered = mid_stretch_probe_candidates_for_gap(103, 495, 392, false, |r| {
            !(260..=320).contains(&r)
        });
        assert!(
            !filtered.contains(&299),
            "dirty midpoint window must be skipped before consuming candidate slots"
        );

        let all6 = [
            ITU_R_BT1702_3,
            OFCOM_ANNEX_1,
            ISO_9241_391,
            NHK_JBA_2020,
            WCAG_2_3_1,
            TRACE_2024,
        ];
        let width = 128_usize;
        let height = 64_usize;
        let sample_frame = make_yuv8_test_frame(width, height, 0, |_, _| 24, 128, 128);
        let format = *sample_frame.format();

        let full_stripes = |pts: i64| {
            let shift = usize::try_from((pts % 6) * 2).expect("shift");
            make_yuv8_test_frame(
                width,
                height,
                pts,
                |x, _| {
                    if ((x + shift) / 4).is_multiple_of(2) {
                        170
                    } else {
                        16
                    }
                },
                128,
                128,
            )
        };
        let clean_varying_dark = |pts: i64| {
            // Alternating dark flat frames so `!repeated` holds and `clears_plateau_slice` holds.
            let y_val = 20_u8 + u8::try_from((pts % 5) * 2).expect("y");
            make_yuv8_test_frame(width, height, pts, |_, _| y_val, 128, 128)
        };
        let sub_area_active = |pts: i64| {
            // ~12% sub-area stripes (rows 0..16, cols 0..64): certified `UnderCovered` in Pass 1
            // (not inconclusive), yet non-empty across ALL stages on every frame!
            let shift = usize::try_from((pts % 6) * 2).expect("shift");
            make_yuv8_test_frame(
                width,
                height,
                pts,
                |x, y| {
                    if y < 16 && x < 64 && ((x + shift) / 4).is_multiple_of(2) {
                        170
                    } else {
                        16
                    }
                },
                128,
                128,
            )
        };
        let nhk_burst_frame = |pts: i64| {
            // 15-frame early burst with sub-area stripes (dark enough for BOTH ITU and NHK) plus
            // a bright highlight band to mimic Dominion `idx=10`'s 15-frame NHK uncounted burst.
            let shift = usize::try_from((pts % 6) * 2).expect("shift");
            make_yuv8_test_frame(
                width,
                height,
                pts,
                |x, y| {
                    if y < 8 {
                        220
                    } else if y < 24 && x < 64 && ((x + shift) / 4).is_multiple_of(2) {
                        160
                    } else {
                        16
                    }
                },
                128,
                128,
            )
        };

        let run_case = |frames: &[Frame], mark_nhk_burst: Option<(usize, usize)>| -> (u64, usize) {
            let mut direct =
                Analyzer::new(&all6, ViewingCondition::Default, format).expect("direct");
            for frame in frames {
                direct.push(frame).expect("direct push");
            }
            let expected = direct.finish().expect("direct finish");

            let mut parallel = ParallelAnalyzer::new(
                &all6,
                ViewingCondition::Default,
                format,
                NonZeroUsize::new(8).expect("8 threads"),
                true,
                0,
            )
            .expect("parallel");
            parallel.set_pattern_workers(4);
            parallel
                .feed(|offer| {
                    for (idx, frame) in frames.iter().enumerate() {
                        let next = frames.get(idx + 1).map(Frame::timestamp);
                        assert_eq!(offer(frame.clone(), next).unwrap(), Offered::Analysed);
                    }
                })
                .expect("feed");
            parallel.allow_retry();
            {
                let primary = parallel.primary_mut();
                primary.flush_async_pattern_bounds();
                primary.release_window();
                let ledger = primary.ledger.as_deref_mut().expect("ledger");
                ledger.prune_settled_stretches();
                assert!(
                    !ledger.stretches.is_empty(),
                    "must have a stretch to replay"
                );
                let first_from = ledger.stretches.first().unwrap().from;
                let last_inconc = ledger.stretches.last().unwrap().last_inconclusive;
                let restart = ledger.stretches.first().unwrap().restart.clone();
                ledger.stretches.clear();
                ledger.stretches.push(super::Stretch {
                    trials: Vec::new(),
                    from: first_from,
                    restart,
                    last_inconclusive: last_inconc,
                    read: None,
                    window_skipped: false,
                });
                ledger.presence.fill(0);
                if let Some((b_lo, b_hi)) = mark_nhk_burst {
                    if ledger.presence.len() <= b_hi {
                        ledger.presence.resize(b_hi + 1, 0);
                    }
                    // Mark stage 1 (NHK) non-empty (`2 << 2`) on the early burst frames.
                    for slot in &mut ledger.presence[b_lo..=b_hi] {
                        *slot = 2 << 2;
                    }
                }
            }
            let decoded = AtomicUsize::new(0);
            let handled = parallel.replay_parallel(
                None,
                4,
                || (),
                |(), first, last, _first_ts, need_frame, emit| {
                    for pos in first..=last {
                        if need_frame(pos) {
                            decoded.fetch_add(1, Ordering::Relaxed);
                            let f = frames[usize::try_from(pos).expect("pos")].clone();
                            if !emit(pos, Some(f)) {
                                break;
                            }
                        } else if !emit(pos, None) {
                            break;
                        }
                    }
                },
            );
            assert!(handled);
            let splits_made = parallel
                .primary_mut()
                .ledger
                .as_deref()
                .map_or(0, |l| l.last_par_splits);
            let got = parallel.finish(None).expect("finish").expect("resolved");
            assert_eq!(got, expected, "replay must match direct Analyzer bit-exact");
            (splits_made, decoded.load(Ordering::Relaxed))
        };

        // Case (a): 392f gap (pts 40..432) with an early 15-frame NHK burst (pts 208..223)
        // followed by 209 clean frames (pts 223..432) -> splits cleanly with 0 retries!
        let frames_clean_tail: Vec<Frame> = (0..470_i64)
            .map(|pts| {
                if (10..40).contains(&pts) || (432..462).contains(&pts) {
                    full_stripes(pts)
                } else if (208..223).contains(&pts) {
                    nhk_burst_frame(pts)
                } else {
                    clean_varying_dark(pts)
                }
            })
            .collect();
        let (splits_a, decoded_a) = run_case(&frames_clean_tail, Some((209, 223)));
        assert!(
            splits_a >= 1,
            "392f gap with early 15f NHK burst + 209 clean frames must split (splits={splits_a})"
        );
        assert!(
            decoded_a < 260,
            "clean verified split must avoid re-decoding the 392f gap (decoded={decoded_a})"
        );

        // Case (b): 392f gap (pts 40..432) that stays continuously active on every frame ->
        // MUST refuse to split (0 splits, 0 retries, bit-exact)!
        let frames_continuous: Vec<Frame> = (0..470_i64)
            .map(|pts| {
                if (10..40).contains(&pts) || (432..462).contains(&pts) {
                    full_stripes(pts)
                } else if (40..432).contains(&pts) {
                    sub_area_active(pts)
                } else {
                    clean_varying_dark(pts)
                }
            })
            .collect();
        let (splits_b, decoded_b) = run_case(&frames_continuous, None);
        assert_eq!(
            splits_b, 0,
            "continuously active 392f gap must refuse speculative split (0 retries)"
        );
        // Without retries, total decoded frames stay bounded by ~1x the stretch + tiny Phase-0 probes.
        assert!(
            decoded_b < frames_continuous.len() + 32,
            "continuously active 392f gap must not trigger a full-stretch retry (decoded={decoded_b})"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "verifies verified-restart trials, presence LPT scoring, and stillness elision parity"
    )]
    fn wave192_verified_restart_trials_presence_lpt_and_still_elision_match_direct() {
        use super::{
            Restart, estimated_pipe_frames, estimated_pipe_frames_for_plan,
            trials_after_verified_restart,
        };
        use crate::analysis::{Offered, ParallelAnalyzer};
        use crate::rule_set::{ISO_9241_391, NHK_JBA_2020, OFCOM_ANNEX_1, TRACE_2024, WCAG_2_3_1};
        use std::sync::Arc;

        // 1. `trials_after_verified_restart` restores progressive trials matching `note_inconclusive`.
        let dummy_restart = Arc::new(Restart {
            photometries: Vec::new(),
            ever_non_grey: false,
            stages: Vec::new(),
        });
        // idx=0 scenario: VerifiedRestart at 9119, first_inconclusive at 9986 (867f ahead).
        let t_idx0 = trials_after_verified_restart(9_119, 9_986, &dummy_restart);
        let ks_idx0: Vec<u32> = t_idx0.iter().map(|(k, _)| *k).collect();
        assert_eq!(
            ks_idx0,
            vec![9_986 - 132, 9_986 - 400],
            "867f gap after VerifiedRestart must populate -132 and -400 trials"
        );
        // Short gap (<= 400f): no trials.
        assert!(trials_after_verified_restart(1_000, 1_400, &dummy_restart).is_empty());
        // Very long gap (> 1300f): all 3 progressive trials (-132, -400, -900).
        let t_long = trials_after_verified_restart(1_000, 2_500, &dummy_restart);
        let ks_long: Vec<u32> = t_long.iter().map(|(k, _)| *k).collect();
        assert_eq!(ks_long, vec![2_500 - 132, 2_500 - 400, 2_500 - 900]);

        // 2. Presence-aware `estimated_pipe_frames_for_plan` does NOT discount `idx=6` when
        //    Pass-1 `presence` is active near `trial_from = 134662`.
        let all6 = [
            ITU_R_BT1702_3,
            OFCOM_ANNEX_1,
            ISO_9241_391,
            NHK_JBA_2020,
            WCAG_2_3_1,
            TRACE_2024,
        ];
        let dummy_frame = make_yuv8_test_frame(64, 64, 0, |_, _| 16, 128, 128);
        let fmt = *dummy_frame.format();
        let analyzer = Analyzer::new(&all6, ViewingCondition::Default, fmt).unwrap();
        let single_trial = vec![(134_662_u32, Arc::clone(&dummy_restart))];
        let est_active = estimated_pipe_frames_for_plan(
            134_294,
            134_293,
            134_895,
            50,
            &single_trial,
            |k| if k == 134_655 { 2 } else { 0 },
            &analyzer.patterns,
        );
        let est_unknown_short = estimated_pipe_frames_for_plan(
            134_294,
            134_293,
            134_895,
            50,
            &single_trial,
            |_| 0,
            &analyzer.patterns,
        );
        let all_empty_bits = 0x5555_u16;
        let est_clean = estimated_pipe_frames_for_plan(
            134_294,
            134_293,
            134_895,
            50,
            &single_trial,
            |k| if k == 134_640 { all_empty_bits } else { 0 },
            &analyzer.patterns,
        );
        assert!(
            est_active > est_clean && est_unknown_short > est_clean,
            "active/unknown presence near trial_from ({est_active}/{est_unknown_short}) must score above clean proven-empty trial ({est_clean})"
        );
        // When narrow trial (-132) is active and wider trial (-400) has proven-empty evidence,
        // reflect wider trial discount (above narrow clean trial, below full undiscounted).
        let two_trials = vec![
            (134_662_u32, Arc::clone(&dummy_restart)),
            (134_394_u32, Arc::clone(&dummy_restart)),
        ];
        let est_wider = estimated_pipe_frames_for_plan(
            134_000,
            133_999,
            134_895,
            50,
            &two_trials,
            |k| {
                if k == 134_660 {
                    2
                } else if k == 134_370 {
                    all_empty_bits
                } else {
                    0
                }
            },
            &analyzer.patterns,
        );
        let est_wider_no_empty = estimated_pipe_frames_for_plan(
            134_000,
            133_999,
            134_895,
            50,
            &two_trials,
            |k| if k == 134_660 { 2 } else { 0 },
            &analyzer.patterns,
        );
        assert!(
            est_wider > est_clean && est_wider < est_wider_no_empty,
            "active narrow + clean wider trial ({est_wider}) must lie between narrow clean ({est_clean}) and undiscounted ({est_wider_no_empty})"
        );
        let _ = estimated_pipe_frames(134_794, 134_293, 134_895, true);

        // 3. End-to-end parallel replay with a long continuously-active history_only stretch
        //    (exercising Stillness Regime A SkipAll -> Regime B HoldOnly -> Regime C Full,
        //    including a diagonal/checkerboard tie-band frame triggering safe fallback!) matches
        //    direct single-pass `Analyzer` bit-for-bit.
        let width = 160_usize;
        let height = 96_usize;
        let make_frame = |pts: i64, mode: u8| -> Frame {
            make_yuv8_test_frame(
                width,
                height,
                pts,
                |x, y| match mode {
                    // Sub-area vertical stripes (active, below area limit -> history_only!)
                    0 => {
                        if (16..48).contains(&y) && (16..96).contains(&x) {
                            if (x / 2).is_multiple_of(2) { 210 } else { 16 }
                        } else {
                            16
                        }
                    }
                    // Full-screen stationary horizontal stripes (inconclusive -> queried!)
                    1 => {
                        if (y / 2).is_multiple_of(2) {
                            220
                        } else {
                            16
                        }
                    }
                    // Both horizontal + vertical stripes (2x axis tie-band!)
                    _ => {
                        if ((x / 2) + (y / 2)).is_multiple_of(2) {
                            220
                        } else {
                            16
                        }
                    }
                },
                128,
                128,
            )
        };
        let format = *make_frame(0, 0).format();

        // 130 frames: frames 0..=84 active sub-area (Regime A SkipAll + Regime B HoldOnly),
        // frames 85..=114 full-screen stripes (queried), frames 115..=129 sub-area (post-cur SkipAll).
        let frames_clean: Vec<Frame> = (0..130_i64)
            .map(|pts| make_frame(pts, u8::from((85..=114).contains(&pts))))
            .collect();
        // Second sequence places a checkerboard (2x tie band) right across k0 to exercise the
        // safe `still_skip_retry` fallback path end-to-end!
        let frames_tie: Vec<Frame> = (0..130_i64)
            .map(|pts| {
                if (55..=70).contains(&pts) {
                    make_frame(pts, 2)
                } else if (85..=114).contains(&pts) {
                    make_frame(pts, 1)
                } else {
                    make_frame(pts, 0)
                }
            })
            .collect();

        for (label, seq) in [
            ("clean_skip", &frames_clean),
            ("tie_band_retry", &frames_tie),
        ] {
            let mut direct = Analyzer::new(&all6, ViewingCondition::Default, format).unwrap();
            for f in seq {
                direct.push(f).unwrap();
            }
            let direct_report = direct.finish().unwrap();

            let mut par = ParallelAnalyzer::new(
                &all6,
                ViewingCondition::Default,
                format,
                NonZeroUsize::new(4).unwrap(),
                true,
                0,
            )
            .unwrap();
            par.set_pattern_workers(2);
            par.feed(|offer| {
                for (idx, f) in seq.iter().enumerate() {
                    let next = seq.get(idx + 1).map(Frame::timestamp);
                    assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .unwrap();
            par.allow_retry();
            let handled = par.replay_parallel(
                None,
                2,
                || (),
                |(), first, last, _ts, need, emit| {
                    for pos in first..=last {
                        if need(pos) {
                            let f = seq[usize::try_from(pos).unwrap()].clone();
                            if !emit(pos, Some(f)) {
                                break;
                            }
                        } else if !emit(pos, None) {
                            break;
                        }
                    }
                },
            );
            assert!(
                handled,
                "{label}: replay_parallel must handle all stretches"
            );
            let par_report = par.finish(None).unwrap().expect("resolved");
            assert_eq!(
                par_report, direct_report,
                "Wave 192 parallel replay ({label}) must match direct Analyzer bit-for-bit"
            );
        }
    }

    #[test]
    fn two_photometric_models_in_a_batch_depend_on_the_rule_sets_and_the_video() {
        use crate::rule_set::{ISO_9241_391, NHK_JBA_2020, OFCOM_ANNEX_1, TRACE_2024, WCAG_2_3_1};

        let all_six = [
            ITU_R_BT1702_3,
            OFCOM_ANNEX_1,
            NHK_JBA_2020,
            ISO_9241_391,
            WCAG_2_3_1,
            TRACE_2024,
        ];
        let sdr = *make_yuv8_test_frame(64, 32, 0, |_, _| 16, 128, 128).format();
        let mut srgb = sdr;
        srgb.colour.transfer = Transfer::Srgb;
        let mut ten_bits = sdr;
        ten_bits.bit_depth = BitDepth::new(10).expect("10 bits");
        let mut large = sdr;
        (large.width, large.height) = (2_048, 1_100);
        for (video, format, rule_sets, two) in [
            ("SDR", sdr, &all_six[..], true),
            ("SDR", sdr, &[ITU_R_BT1702_3, OFCOM_ANNEX_1], true),
            ("SDR", sdr, &[NHK_JBA_2020, ISO_9241_391], true),
            ("SDR", sdr, &[ITU_R_BT1702_3, NHK_JBA_2020], false),
            ("SDR", sdr, &[OFCOM_ANNEX_1, ISO_9241_391], false),
            ("SDR", sdr, &[OFCOM_ANNEX_1], false),
            ("SDR", sdr, &[WCAG_2_3_1, TRACE_2024], false),
            ("sRGB", srgb, &all_six, false),
            ("10-bit SDR", ten_bits, &all_six, false),
            ("large SDR", large, &all_six, false),
        ] {
            let mut analyzer =
                Analyzer::new(rule_sets, ViewingCondition::Default, format).expect("analyzer");
            let width = usize::try_from(format.width).expect("width");
            analyzer.bands = Arc::new(
                Bands::with_threads(width, NonZeroUsize::new(4).expect("4")).expect("bands"),
            );
            let names: Vec<_> = rule_sets.iter().map(|rules| rules.short_name).collect();
            assert_eq!(analyzer.batches_two_models(), two, "{video}, {names:?}");
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "verifies weighted priority pool LPT scheduling, presence density, and motion-skip parity"
    )]
    fn wave197_weighted_priority_pool_lpt_presence_density_and_motion_skip_match_direct() {
        use super::{
            HalfPoolSlots, Restart, WorkerBands, dominant_priority_split,
            estimated_pipe_frames_for_plan,
        };
        use crate::analysis::{Offered, ParallelAnalyzer};
        use crate::rule_set::{ISO_9241_391, NHK_JBA_2020, OFCOM_ANNEX_1, TRACE_2024, WCAG_2_3_1};
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

        // 1. Dominant-stretch priority thread allocation never exceeds `total_threads`.
        assert_eq!(
            dominant_priority_split(&[2444, 784, 603, 456], 4, 24, true),
            Some((9, 5)),
            "24t/4w with dominant 2444 vs 784 must allocate 9 + 5 + 5 + 5"
        );
        assert_eq!(
            dominant_priority_split(&[900, 800, 700, 600], 4, 24, true),
            None,
            "balanced stretches must stay uniform 6 + 6 + 6 + 6"
        );
        assert_eq!(
            dominant_priority_split(&[2000, 800, 400], 3, 24, true),
            None,
            "24t/3w must stay 8 + 8 + 8"
        );
        assert_eq!(
            dominant_priority_split(&[2000, 800, 400], 3, 24, false),
            Some((12, 6)),
            "with one photometric model a pool of 6 has nothing to measure side by side"
        );
        for (total, workers, expected) in [
            (8, 2, None),
            (17, 2, None),
            (18, 3, Some((9, 4))),
            (23, 3, Some((11, 6))),
            (30, 3, None),
            (31, 3, Some((15, 8))),
            (32, 3, Some((16, 8))),
            (31, 4, Some((13, 6))),
            (35, 4, None),
            (36, 4, Some((12, 8))),
            (39, 5, Some((19, 5))),
            (40, 5, None),
            (62, 5, None),
            (63, 5, Some((31, 8))),
        ] {
            assert_eq!(
                dominant_priority_split(&[2444, 784, 603, 456], workers, total, true),
                expected,
                "{total} threads, {workers} workers"
            );
        }
        assert_eq!(
            dominant_priority_split(&[2444, 784, 603, 456], 4, 16, true),
            None,
            "16t/4w must not drop regular workers below 4 threads or starve priority"
        );
        assert_eq!(
            dominant_priority_split(&[2444, 784, 603], 3, 12, true),
            None,
            "12t/3w must not drop regular workers below 4 threads"
        );
        assert_eq!(
            dominant_priority_split(&[2444, 784, 603, 456], 4, 32, true),
            None,
            "32t/4w must stay 8 + 8 + 8 + 8"
        );
        for (total, wc, scores) in [
            (24_usize, 4_usize, [2444_u32, 784, 603, 456].as_slice()),
            (32, 3, [1800, 900, 400].as_slice()),
            (20, 4, [2000, 800, 500, 300].as_slice()),
            (36, 4, [2000, 900, 500, 300].as_slice()),
        ] {
            if let Some((prio, other)) = dominant_priority_split(scores, wc, total, true) {
                let half = total / 2;
                assert!(
                    prio <= half && prio > total / wc && other >= 4,
                    "split ({prio}, {other}) out of expected bounds for total={total}, wc={wc}"
                );
                assert!(
                    prio + (wc - 1) * other <= total,
                    "weighted priority allocation must never oversubscribe total_threads ({total})"
                );
                if wc == 4 {
                    assert!(
                        half + 2 * other <= total,
                        "3-active fallback half + 2*other must never oversubscribe ({total})"
                    );
                }
            }
        }

        // 2. Priority `WorkerBands` transitions: 4 active (prio+other+other+other) ->
        //    3 active (after priority worker drops: half+other+other) -> 2 active (half+half) ->
        //    1 active (shared), plus priority worker surviving to 2 active (half) -> 1 active (shared).
        let width = 64_usize;
        let total = 8_usize;
        let half = 4_usize;
        let prio = 3_usize;
        let other = 1_usize;
        let shared =
            Arc::new(Bands::with_threads(width, NonZeroUsize::new(total).unwrap()).unwrap());
        let slots = HalfPoolSlots::new(width, half);
        let active = AtomicUsize::new(4);
        let prio_active = AtomicBool::new(true);

        let wb0 = WorkerBands::new_with_priority(
            Arc::new(Bands::with_threads(width, NonZeroUsize::new(prio).unwrap()).unwrap()),
            &shared,
            &active,
            Some(&slots),
            true,
            true,
            Some(&prio_active),
        );
        let make_reg = || {
            let w =
                Arc::new(Bands::with_threads(width, NonZeroUsize::new(other).unwrap()).unwrap());
            WorkerBands::new_with_priority(
                w,
                &shared,
                &active,
                Some(&slots),
                true,
                false,
                Some(&prio_active),
            )
        };
        let wb1 = make_reg();
        let wb2 = make_reg();
        let wb3 = make_reg();

        // Active = 4: Worker 0 gets its dedicated `prio` pool, Workers 1..3 get `other`.
        let (p0, _) = wb0.select();
        let (p1, _) = wb1.select();
        let (p2, _) = wb2.select();
        let (p3, _) = wb3.select();
        assert_eq!(p0.thread_count(), prio);
        assert_eq!(p1.thread_count(), other);
        assert_eq!(p2.thread_count(), other);
        assert_eq!(p3.thread_count(), other);
        assert!(
            p0.thread_count() + p1.thread_count() + p2.thread_count() + p3.thread_count() <= total
        );

        // Worker 0 finishes and drops its pool before clearing `prio_active` and `active`.
        drop(p0);
        drop(wb0);
        prio_active.store(false, Ordering::Release);
        active.store(3, Ordering::Release);

        // Active = 3, priority worker gone: exactly ONE regular worker upgrades to slot 0 (`half`).
        let (q1, _) = wb1.select();
        let (q2, _) = wb2.select();
        let (q3, _) = wb3.select();
        assert_eq!(q1.thread_count(), half);
        assert_eq!(q2.thread_count(), other);
        assert_eq!(q3.thread_count(), other);
        assert!(q1.thread_count() + q2.thread_count() + q3.thread_count() <= total);

        // Worker 3 exits -> active = 2: both remaining workers hold disjoint half slots!
        drop(q3);
        drop(wb3);
        active.store(2, Ordering::Release);
        let (r1, _) = wb1.select();
        let (r2, _) = wb2.select();
        assert_eq!(r1.thread_count(), half);
        assert_eq!(r2.thread_count(), half);
        assert!(
            !Arc::ptr_eq(&r1, &r2),
            "active==2 must hold disjoint half pools"
        );
        assert!(r1.thread_count() + r2.thread_count() <= total);

        // Worker 2 exits -> active = 1: Worker 1 releases half slot and upgrades to `shared`.
        drop(r2);
        drop(wb2);
        active.store(1, Ordering::Release);
        let (s1, _) = wb1.select();
        assert!(Arc::ptr_eq(&s1, &shared));
        assert_eq!(slots.claimed.load(Ordering::Acquire), 0);
        drop(s1);
        drop(wb1);

        // Also verify priority worker surviving down to active==2 upgrades prio -> half -> shared.
        prio_active.store(true, Ordering::Release);
        active.store(3, Ordering::Release);
        let wb_prio = WorkerBands::new_with_priority(
            Arc::new(Bands::with_threads(width, NonZeroUsize::new(prio).unwrap()).unwrap()),
            &shared,
            &active,
            Some(&slots),
            true,
            true,
            Some(&prio_active),
        );
        let (u3, _) = wb_prio.select();
        assert_eq!(u3.thread_count(), prio);
        active.store(2, Ordering::Release);
        let (u2, _) = wb_prio.select();
        assert_eq!(u2.thread_count(), half);
        active.store(1, Ordering::Release);
        let (u1, _) = wb_prio.select();
        assert!(Arc::ptr_eq(&u1, &shared));
        assert_eq!(slots.claimed.load(Ordering::Acquire), 0);

        // 3. LPT presence-density ordering: dense `idx=6`-like 603f stretch beats 456f, 389f, 244f.
        let all6 = [
            ITU_R_BT1702_3,
            OFCOM_ANNEX_1,
            ISO_9241_391,
            NHK_JBA_2020,
            WCAG_2_3_1,
            TRACE_2024,
        ];
        let dummy_frame = make_yuv8_test_frame(64, 64, 0, |_, _| 16, 128, 128);
        let fmt = *dummy_frame.format();
        let analyzer = Analyzer::new(&all6, ViewingCondition::Default, fmt).unwrap();
        let dummy_restart = Arc::new(Restart {
            photometries: Vec::new(),
            ever_non_grey: false,
            stages: Vec::new(),
        });
        let idx6_trial = vec![(134_662_u32, Arc::clone(&dummy_restart))];
        let score_idx6 = estimated_pipe_frames_for_plan(
            134_294,
            134_293,
            134_895,
            80,
            &idx6_trial,
            |_| 0,
            &analyzer.patterns,
        );
        let score_idx2 = estimated_pipe_frames_for_plan(
            35_455,
            35_454,
            35_909,
            50,
            &[],
            |_| 0,
            &analyzer.patterns,
        );
        let score_idx7 = estimated_pipe_frames_for_plan(
            136_586,
            136_585,
            136_828,
            25,
            &[],
            |_| 0,
            &analyzer.patterns,
        );
        assert!(
            score_idx6 > score_idx2 && score_idx2 > score_idx7,
            "dense idx=6 ({score_idx6}) must schedule ahead of idx=2 ({score_idx2}) and idx=7 ({score_idx7})"
        );
        // Full-span stretch with proven-empty prefix deducts empty frames so dense beats sparse.
        let all_empty_bits = 0x5555_u16;
        let score_sparse = estimated_pipe_frames_for_plan(
            100,
            99,
            520,
            5,
            &[],
            |k| if k < 480 { all_empty_bits } else { 0 },
            &analyzer.patterns,
        );
        assert!(
            score_sparse < 100 && score_idx7 > score_sparse,
            "sparse stretch with proven-empty prefix ({score_sparse}) must score below dense idx=7 ({score_idx7})"
        );

        // 4. End-to-end parallel replay with 3 stretches where stretch 0 is > 2x longer than
        //    stretches 1 & 2, exercising weighted priority pool + MOTION_SKIP_COUNTERS +
        //    StillMode::SkipAll/HoldOnly/Full -> 100% bit-exact parity with direct Analyzer!
        let w = 160_usize;
        let h = 96_usize;
        let mk = |pts: i64, kind: u8| -> Frame {
            make_yuv8_test_frame(
                w,
                h,
                pts,
                |x, y| match kind {
                    0 => 16, // black (clean restart gap)
                    1 => {
                        // Sub-area stripes (active, history_only)
                        if (16..48).contains(&y) && (16..96).contains(&x) {
                            let shift = usize::try_from(pts % 4).unwrap_or(0);
                            if usize::midpoint(x, shift).is_multiple_of(2) {
                                210
                            } else {
                                16
                            }
                        } else {
                            16
                        }
                    }
                    _ => {
                        // Full-frame stripes (inconclusive / queried)
                        let shift = usize::try_from(pts % 4).unwrap_or(0);
                        if usize::midpoint(x, shift).is_multiple_of(2) {
                            215
                        } else {
                            16
                        }
                    }
                },
                128,
                128,
            )
        };
        let mut seq = Vec::new();
        let mut pts = 0_i64;
        // Stretch 0 (dominant: 95 history_only + 25 full-frame = 120f)
        for _ in 0..95 {
            seq.push(mk(pts, 1));
            pts += 1;
        }
        for _ in 0..25 {
            seq.push(mk(pts, 2));
            pts += 1;
        }
        // Clean restart gap (30 black frames)
        for _ in 0..30 {
            seq.push(mk(pts, 0));
            pts += 1;
        }
        // Stretch 1 (short: 25 history_only + 15 full-frame = 40f)
        for _ in 0..25 {
            seq.push(mk(pts, 1));
            pts += 1;
        }
        for _ in 0..15 {
            seq.push(mk(pts, 2));
            pts += 1;
        }
        // Clean restart gap (30 black frames)
        for _ in 0..30 {
            seq.push(mk(pts, 0));
            pts += 1;
        }
        // Stretch 2 (short: 25 history_only + 15 full-frame = 40f)
        for _ in 0..25 {
            seq.push(mk(pts, 1));
            pts += 1;
        }
        for _ in 0..15 {
            seq.push(mk(pts, 2));
            pts += 1;
        }
        let format = *seq[0].format();
        let mut direct = Analyzer::new(&all6, ViewingCondition::Default, format).unwrap();
        for f in &seq {
            direct.push(f).unwrap();
        }
        let direct_report = direct.finish().unwrap();

        let mut par = ParallelAnalyzer::new(
            &all6,
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(12).unwrap(),
            true,
            0,
        )
        .unwrap();
        par.set_pattern_workers(3);
        par.feed(|offer| {
            for (idx, f) in seq.iter().enumerate() {
                let next = seq.get(idx + 1).map(Frame::timestamp);
                assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
            }
        })
        .unwrap();
        par.allow_retry();
        let handled = par.replay_parallel(
            None,
            3,
            || (),
            |(), first, last, _ts, need, emit| {
                for pos in first..=last {
                    if need(pos) {
                        let f = seq[usize::try_from(pos).unwrap()].clone();
                        if !emit(pos, Some(f)) {
                            break;
                        }
                    } else if !emit(pos, None) {
                        break;
                    }
                }
            },
        );
        assert!(
            handled,
            "replay_parallel must handle dominant + short stretches"
        );
        let par_report = par.finish(None).unwrap().expect("resolved");
        assert_eq!(
            par_report, direct_report,
            "Wave 197 dominant-priority replay + MOTION_SKIP_COUNTERS must match direct Analyzer bit-for-bit"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "Wave 205 end-to-end test covering 2x12t worker cap, 3-state LPT scoring, split_dual step_bands, and bit-exact replay"
    )]
    fn wave205_replay_2x12t_and_3state_lpt_scoring() {
        use super::{Restart, estimated_pipe_frames_for_plan, replay_worker_count};
        use crate::analysis::{BatchFrame, Offered, ParallelAnalyzer, ReplayBatchEntry};
        use crate::pattern::PatternDetector;
        use crate::rule_set::{ISO_9241_391, NHK_JBA_2020, OFCOM_ANNEX_1, TRACE_2024, WCAG_2_3_1};
        use std::sync::Arc;

        // 1. Worker count honors requested workers bounded by `potential_plans` (>= 1).
        assert_eq!(replay_worker_count(4, 10, 24), 4);
        assert_eq!(replay_worker_count(8, 10, 24), 8);
        assert_eq!(replay_worker_count(4, 1, 24), 1);
        assert_eq!(replay_worker_count(4, 10, 12), 4);
        assert_eq!(replay_worker_count(4, 10, 8), 4);
        assert_eq!(replay_worker_count(3, 2, 8), 2);

        // 2. 3-state presence + `inc_count` LPT scoring:
        //    - Heavy dense `idx=10`-like stretch (2,444f, 279 inc, trials with ZERO proven-empty
        //      evidence near `tf`) MUST NOT be falsely discounted and MUST rank #1 above sparse
        //      4,307f / 3,810f stretches (whether clean-trial or mostly empty) AND dense idx=6/9!
        //    - Dense idx=6 / idx=9 rank above sparse clean-trial 4,307f / 3,810f stretches.
        let all6 = [
            ITU_R_BT1702_3,
            OFCOM_ANNEX_1,
            ISO_9241_391,
            NHK_JBA_2020,
            WCAG_2_3_1,
            TRACE_2024,
        ];
        let dummy_frame = make_yuv8_test_frame(64, 64, 0, |_, _| 16, 128, 128);
        let fmt = *dummy_frame.format();
        let analyzer = Analyzer::new(&all6, ViewingCondition::Default, fmt).unwrap();
        let dummy_restart = Arc::new(Restart {
            photometries: Vec::new(),
            ever_non_grey: false,
            stages: Vec::new(),
        });
        let all_empty_bits = 0x5555_u16;

        let idx10_trials = vec![
            (158_266_u32, Arc::clone(&dummy_restart)),
            (157_998_u32, Arc::clone(&dummy_restart)),
        ];
        let score_idx10 = estimated_pipe_frames_for_plan(
            155_964,
            155_963,
            158_406,
            279,
            &idx10_trials,
            |k| if k % 3 == 0 { 2 } else { 0 },
            &analyzer.patterns,
        );
        // Even with 100% unknown presence, idx=10 (2,444f, 279 inc) beats 4,307f sparse stretches.
        let score_idx10_unknown = estimated_pipe_frames_for_plan(
            155_964,
            155_963,
            158_406,
            279,
            &idx10_trials,
            |_| 0,
            &analyzer.patterns,
        );
        let sparse_4307_trials = vec![(4_200_u32, Arc::clone(&dummy_restart))];
        let score_sparse_4307_clean = estimated_pipe_frames_for_plan(
            100,
            99,
            4_405,
            8,
            &sparse_4307_trials,
            |k| if k == 4_180 { all_empty_bits } else { 0 },
            &analyzer.patterns,
        );
        let score_sparse_4307_all_unknown =
            estimated_pipe_frames_for_plan(100, 99, 4_405, 8, &[], |_| 0, &analyzer.patterns);
        let sparse_3810_trials = vec![(3_700_u32, Arc::clone(&dummy_restart))];
        let score_sparse_3810_clean = estimated_pipe_frames_for_plan(
            100,
            99,
            3_908,
            6,
            &sparse_3810_trials,
            |k| if k == 3_680 { all_empty_bits } else { 0 },
            &analyzer.patterns,
        );
        let score_idx9_dense = estimated_pipe_frames_for_plan(
            140_000,
            139_999,
            140_782,
            140,
            &[],
            |k| if k % 2 == 0 { 2 } else { 0 },
            &analyzer.patterns,
        );
        let score_idx6_dense = estimated_pipe_frames_for_plan(
            134_294,
            134_293,
            134_895,
            110,
            &[(134_662_u32, Arc::clone(&dummy_restart))],
            |k| if k % 2 == 0 { 2 } else { 0 },
            &analyzer.patterns,
        );
        assert!(
            score_idx10 > score_idx10_unknown
                && score_idx10_unknown > score_sparse_4307_all_unknown
                && score_idx10_unknown > score_sparse_4307_clean
                && score_idx10_unknown > score_sparse_3810_clean
                && score_idx10 > score_idx9_dense
                && score_idx9_dense > score_idx6_dense
                && score_sparse_4307_all_unknown > score_sparse_4307_clean
                && score_sparse_4307_clean > score_sparse_3810_clean,
            "LPT ordering violated: idx10={score_idx10} idx10_unk={score_idx10_unknown} \
             idx9={score_idx9_dense} idx6={score_idx6_dense} \
             sparse4307_clean={score_sparse_4307_clean} sparse4307_unk={score_sparse_4307_all_unknown} \
             sparse3810_clean={score_sparse_3810_clean}"
        );

        // 3. `prepare_replay_batch` `split_dual` uses `step_bands.thread_count()`, NOT stale
        //    `self.bands.thread_count()`!
        let mut batch_analyzer = Analyzer::new(&all6, ViewingCondition::Default, fmt).unwrap();
        assert!(
            batch_analyzer.bands.is_single_threaded(),
            "Analyzer::new defaults to single-threaded self.bands"
        );
        let entries_12: Vec<ReplayBatchEntry<'_>> = (0..12_u32)
            .map(|i| {
                let f = make_yuv8_test_frame(
                    64,
                    64,
                    i64::from(i),
                    |x, _| {
                        if (x / 2 + i as usize).is_multiple_of(2) {
                            200
                        } else {
                            16
                        }
                    },
                    128,
                    128,
                );
                ReplayBatchEntry {
                    number: i + 1,
                    frame: BatchFrame::Owned(f),
                    current: true,
                    needs_area: false,
                    presence_bits: 0,
                    still_skip_mode: PatternDetector::STILL_FULL,
                }
            })
            .collect();
        let bands_12t = Bands::with_threads(64, NonZeroUsize::new(12).unwrap()).unwrap();
        let prep_upgraded = batch_analyzer
            .prepare_replay_batch(entries_12, 0, true, Some(&bands_12t))
            .expect("prepare with upgraded 12t step_bands");
        assert_eq!(prep_upgraded.dual_items.len(), 12);
        assert!(
            prep_upgraded.dual_items.iter().all(|item| item.5),
            "12 non-repeat frames with 12t step_bands must enable split_dual even when self.bands is 1t!"
        );
        let entries_4: Vec<ReplayBatchEntry<'_>> = (0..4_u32)
            .map(|i| {
                let f = make_yuv8_test_frame(
                    64,
                    64,
                    i64::from(i),
                    |x, _| {
                        if (x / 2 + i as usize).is_multiple_of(2) {
                            200
                        } else {
                            16
                        }
                    },
                    128,
                    128,
                );
                ReplayBatchEntry {
                    number: i + 1,
                    frame: BatchFrame::Owned(f),
                    current: true,
                    needs_area: false,
                    presence_bits: 0,
                    still_skip_mode: PatternDetector::STILL_FULL,
                }
            })
            .collect();
        let prep_stale_1t = batch_analyzer
            .prepare_replay_batch(entries_4, 0, true, None)
            .expect("prepare with None step_bands");
        assert!(
            prep_stale_1t.dual_items.iter().all(|item| !item.5),
            "1t self.bands with step_bands=None must keep split_dual disabled"
        );

        // 4. End-to-end 12-thread (`2 × 6t` capped at 2 workers!) parallel replay matches direct
        //    single-pass `Analyzer` bit-for-bit across multiple stretches.
        let w = 160_usize;
        let h = 96_usize;
        let mk = |pts: i64, kind: u8| -> Frame {
            make_yuv8_test_frame(
                w,
                h,
                pts,
                |x, y| match kind {
                    0 => 16,
                    1 => {
                        if (16..48).contains(&y) && (16..96).contains(&x) {
                            let shift = usize::try_from(pts % 4).unwrap_or(0);
                            if usize::midpoint(x, shift).is_multiple_of(2) {
                                210
                            } else {
                                16
                            }
                        } else {
                            16
                        }
                    }
                    _ => {
                        if (y / 2).is_multiple_of(2) {
                            220
                        } else {
                            16
                        }
                    }
                },
                128,
                128,
            )
        };
        let mut seq = Vec::new();
        let mut pts = 0_i64;
        for (hist_n, cur_n) in [(60_usize, 20_usize), (35, 18), (25, 15)] {
            for _ in 0..hist_n {
                seq.push(mk(pts, 1));
                pts += 1;
            }
            for _ in 0..cur_n {
                seq.push(mk(pts, 2));
                pts += 1;
            }
            for _ in 0..35 {
                seq.push(mk(pts, 0));
                pts += 1;
            }
        }
        let format = *seq[0].format();
        let mut direct = Analyzer::new(&all6, ViewingCondition::Default, format).unwrap();
        for f in &seq {
            direct.push(f).unwrap();
        }
        let direct_report = direct.finish().unwrap();

        let mut par = ParallelAnalyzer::new(
            &all6,
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(12).unwrap(),
            true,
            0,
        )
        .unwrap();
        par.set_pattern_workers(4);
        par.feed(|offer| {
            for (idx, f) in seq.iter().enumerate() {
                let next = seq.get(idx + 1).map(Frame::timestamp);
                assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
            }
        })
        .unwrap();
        par.allow_retry();
        let handled = par.replay_parallel(
            None,
            4,
            || (),
            |(), first, last, _ts, need, emit| {
                for pos in first..=last {
                    if need(pos) {
                        let f = seq[usize::try_from(pos).unwrap()].clone();
                        if !emit(pos, Some(f)) {
                            break;
                        }
                    } else if !emit(pos, None) {
                        break;
                    }
                }
            },
        );
        assert!(
            handled,
            "2xN capped replay_parallel must handle all stretches"
        );
        let par_report = par.finish(None).unwrap().expect("resolved");
        assert_eq!(
            par_report, direct_report,
            "Wave 205 2-worker topology + 3-state LPT + RSS/split_dual fixes must match direct Analyzer bit-for-bit"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "Wave 229c unit test covering long-pretrial LPT weighting, early priority release, parallel single-frame witness, and coalesced flush_pretrial parity"
    )]
    fn wave229c_replay_pretrial_lpt_parallel_witness_coalesced_pretrial_and_early_priority_release()
    {
        use super::{
            HalfPoolSlots, Restart, WitnessStop, WorkerBands, build_witness_photo_groups,
            dominant_priority_split, estimated_pipe_frames_for_plan,
            witness_frames_parallel_windowed, witness_single_frame,
        };
        use crate::analysis::{Offered, ParallelAnalyzer};
        use crate::rule_set::{ISO_9241_391, NHK_JBA_2020, OFCOM_ANNEX_1, TRACE_2024, WCAG_2_3_1};
        use std::collections::BTreeMap;
        use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
        use std::sync::{Arc, Mutex};

        let all6 = [
            ITU_R_BT1702_3,
            OFCOM_ANNEX_1,
            ISO_9241_391,
            NHK_JBA_2020,
            WCAG_2_3_1,
            TRACE_2024,
        ];
        let dummy_frame = make_yuv8_test_frame(64, 64, 0, |_, _| 16, 128, 128);
        let fmt = *dummy_frame.format();
        let analyzer = Analyzer::new(&all6, ViewingCondition::Default, fmt).unwrap();
        let dummy_restart = Arc::new(Restart {
            photometries: Vec::new(),
            ever_non_grey: false,
            stages: Vec::new(),
        });
        let all_empty_bits = 0x5555_u16;

        // 1. Long-pretrial LPT weighting: a 3,788f stretch with a late `clean_trial` (`idx=3`)
        //    must rank well ahead of short stretches (456f / 244f) and launch early alongside
        //    `idx=10` / `idx=9` / `idx=6`, while `idx=10` stays #1 and dominant in
        //    `dominant_priority_split`.
        let score_idx10 = estimated_pipe_frames_for_plan(
            155_964,
            155_963,
            158_406,
            279,
            &[
                (158_266_u32, Arc::clone(&dummy_restart)),
                (157_998_u32, Arc::clone(&dummy_restart)),
            ],
            |k| if k % 3 == 0 { 2 } else { 0 },
            &analyzer.patterns,
        );
        let score_idx9 = estimated_pipe_frames_for_plan(
            140_000,
            139_999,
            140_782,
            140,
            &[],
            |k| if k % 2 == 0 { 2 } else { 0 },
            &analyzer.patterns,
        );
        let score_idx3_long_pretrial = estimated_pipe_frames_for_plan(
            100,
            99,
            3_886,
            10,
            &[(3_740_u32, Arc::clone(&dummy_restart))],
            |k| if k == 3_720 { all_empty_bits } else { 0 },
            &analyzer.patterns,
        );
        let score_idx6 = estimated_pipe_frames_for_plan(
            134_294,
            134_293,
            134_895,
            110,
            &[(134_662_u32, Arc::clone(&dummy_restart))],
            |k| if k % 2 == 0 { 2 } else { 0 },
            &analyzer.patterns,
        );
        let score_short_456 = estimated_pipe_frames_for_plan(
            35_455,
            35_454,
            35_909,
            50,
            &[],
            |_| 0,
            &analyzer.patterns,
        );
        let score_short_244 = estimated_pipe_frames_for_plan(
            136_586,
            136_585,
            136_828,
            25,
            &[],
            |_| 0,
            &analyzer.patterns,
        );
        assert!(
            score_idx10 > score_idx9
                && score_idx3_long_pretrial > score_idx6
                && score_idx3_long_pretrial > score_short_456
                && score_short_456 > score_short_244,
            "long-pretrial idx=3 ({score_idx3_long_pretrial}) must launch early alongside idx=9 ({score_idx9}) / idx=6 ({score_idx6}) ahead of short stretches ({score_short_456}, {score_short_244}), with idx=10 ({score_idx10}) #1"
        );
        let mut sorted_scores = [
            score_idx10,
            score_idx9,
            score_idx3_long_pretrial,
            score_idx6,
            score_short_456,
            score_short_244,
        ];
        sorted_scores.sort_by_key(|&s| std::cmp::Reverse(s));
        assert_eq!(sorted_scores[0], score_idx10, "idx=10 must remain #1");
        assert_eq!(
            dominant_priority_split(&sorted_scores, 4, 24, true),
            Some((9, 5)),
            "idx=10 must remain dominant in dominant_priority_split (sorted={sorted_scores:?})"
        );

        // 2. Early `priority_worker_active` release + `WorkerBands::release_priority`:
        //    When Worker 0 finishes `first_plan` and picks up another stretch, switching to an
        //    `other`-thread pool and clearing `priority_worker_active` allows one worker to
        //    upgrade to `half` at `active == 3` (then `2 × half -> 1 × shared`) with zero
        //    oversubscription.
        let width = 64_usize;
        let total = 24_usize;
        let half = 12_usize;
        let prio = 9_usize;
        let other = 5_usize;
        let shared =
            Arc::new(Bands::with_threads(width, NonZeroUsize::new(total).unwrap()).unwrap());
        let slots = HalfPoolSlots::new(width, half);
        let active = AtomicUsize::new(4);
        let prio_active = AtomicBool::new(true);

        let mut wb0 = WorkerBands::new_with_priority(
            Arc::new(Bands::with_threads(width, NonZeroUsize::new(prio).unwrap()).unwrap()),
            &shared,
            &active,
            Some(&slots),
            true,
            true,
            Some(&prio_active),
        );
        let make_reg = || {
            WorkerBands::new_with_priority(
                Arc::new(Bands::with_threads(width, NonZeroUsize::new(other).unwrap()).unwrap()),
                &shared,
                &active,
                Some(&slots),
                true,
                false,
                Some(&prio_active),
            )
        };
        let wb1 = make_reg();
        let wb2 = make_reg();
        let wb3 = make_reg();

        // While `prio_active == true` and `active == 3` (wb3 finished), no worker upgrades to half.
        drop(wb3);
        active.store(3, Ordering::Release);
        assert_eq!(wb0.select().0.thread_count(), prio);
        assert_eq!(wb1.select().0.thread_count(), other);
        assert_eq!(wb2.select().0.thread_count(), other);

        // Worker 0 completes `first_plan` and stays alive for another stretch: switches to `other`
        // pool and releases `prio_active`.
        wb0.release_priority(Arc::new(
            Bands::with_threads(width, NonZeroUsize::new(other).unwrap()).unwrap(),
        ));
        prio_active.store(false, Ordering::Release);

        // Now at `active == 3`, exactly ONE of the 3 workers (including wb0!) upgrades to `half`,
        // while the other two stay on `other` (`12 + 5 + 5 = 22 <= 24`).
        let (a1, _) = wb1.select();
        let (a0, _) = wb0.select();
        let (a2, _) = wb2.select();
        assert_eq!(a1.thread_count(), half);
        assert_eq!(a0.thread_count(), other);
        assert_eq!(a2.thread_count(), other);
        assert!(a0.thread_count() + a1.thread_count() + a2.thread_count() <= total);

        // Worker 2 finishes -> `active == 2`: wb0 and wb1 hold disjoint `half` slots (`2 × 12t`).
        drop(a2);
        drop(wb2);
        active.store(2, Ordering::Release);
        let (b0, _) = wb0.select();
        let (b1, _) = wb1.select();
        assert_eq!(b0.thread_count(), half);
        assert_eq!(b1.thread_count(), half);
        assert!(!Arc::ptr_eq(&b0, &b1));
        assert!(b0.thread_count() + b1.thread_count() <= total);

        // Worker 1 finishes -> `active == 1`: wb0 upgrades cleanly to `shared` (`24t`).
        drop(b1);
        drop(wb1);
        active.store(1, Ordering::Release);
        let (c0, _) = wb0.select();
        assert!(Arc::ptr_eq(&c0, &shared));
        assert_eq!(slots.claimed.load(Ordering::Acquire), 0);

        // 3. Parallel `witness_single_frame` (with multi-threaded `step_bands`) and
        //    `witness_frames_parallel_windowed` match single-threaded exact witness bit-for-bit,
        //    preserve `WitnessStop` early-stop semantics, and stay within `max_pool`.
        let w = 128_usize;
        let h = 64_usize;
        let striped = make_yuv8_test_frame(
            w,
            h,
            0,
            |x, _| if (x / 4).is_multiple_of(2) { 24 } else { 220 },
            128,
            128,
        );
        let empty = make_yuv8_test_frame(w, h, 1, |_, _| 30, 128, 128);
        let sub_stripe = make_yuv8_test_frame(
            w,
            h,
            2,
            |x, y| {
                if (8..40).contains(&y) && (16..96).contains(&x) {
                    if (x / 2).is_multiple_of(2) { 215 } else { 20 }
                } else {
                    20
                }
            },
            128,
            128,
        );
        let p_fmt = *striped.format();
        let p_analyzer = Analyzer::new(&all6, ViewingCondition::Default, p_fmt).unwrap();
        let groups = build_witness_photo_groups(&p_analyzer.patterns, &p_analyzer.photometries);
        assert!(groups.len() >= 2, "All-6 exercises dual-photo join path");
        let all_mask: u16 = groups.iter().fold(0_u16, |acc, g| acc | g.stage_mask);
        let par_bands = Bands::with_threads(w, NonZeroUsize::new(4).unwrap()).unwrap();
        let pool_seq = Mutex::new(Vec::new());
        let pool_par = Mutex::new(Vec::new());
        for (idx, frame) in [&empty, &striped, &sub_stripe].into_iter().enumerate() {
            let k = u32::try_from(idx + 1).unwrap();
            let seq_res: BTreeMap<(u32, usize), bool> = witness_single_frame(
                k,
                all_mask,
                frame,
                &groups,
                w,
                None,
                &pool_seq,
                4,
                WitnessStop::None,
            )
            .into_iter()
            .map(|(fk, si, found)| ((fk, si), found))
            .collect();
            let par_res: BTreeMap<(u32, usize), bool> = witness_single_frame(
                k,
                all_mask,
                frame,
                &groups,
                w,
                Some(&par_bands),
                &pool_par,
                4,
                WitnessStop::None,
            )
            .into_iter()
            .map(|(fk, si, found)| ((fk, si), found))
            .collect();
            assert_eq!(
                par_res, seq_res,
                "parallel witness_single_frame must match single-threaded bit-for-bit on frame {k}"
            );
        }
        assert!(
            pool_par.lock().unwrap().len() <= 4,
            "parallel witness_single_frame must respect max_pool cap"
        );
        // Verify `AnyStageFound` atomic early-stop on parallel `witness_single_frame`.
        let aborted = AtomicBool::new(false);
        let hit = witness_single_frame(
            10,
            all_mask,
            &striped,
            &groups,
            w,
            Some(&par_bands),
            &pool_par,
            4,
            WitnessStop::AnyStageFound(&aborted),
        );
        assert!(aborted.load(Ordering::Relaxed));
        assert!(hit.iter().any(|&(_, _, f)| f));
        let skipped = witness_single_frame(
            11,
            all_mask,
            &empty,
            &groups,
            w,
            Some(&par_bands),
            &pool_par,
            4,
            WitnessStop::AnyStageFound(&aborted),
        );
        assert_eq!(skipped, []);

        // Verify `witness_frames_parallel_windowed` isolates early-stop per window slot while
        // keeping `u8::MAX` forward empty-run frames immune to early-stop.
        let max_found: Vec<[AtomicU32; 16]> = (0..2)
            .map(|_| std::array::from_fn(|_| AtomicU32::new(0)))
            .collect();
        let w0_slots = [0_u8; 8];
        let w1_slots = [1_u8; 8];
        let fwd_slots = [u8::MAX; 8];
        // Pre-seed window 0 as having found a newer frame at k=50 on all stages.
        for slot_atomic in &max_found[0] {
            slot_atomic.store(50, Ordering::Relaxed);
        }
        let windowed_out = witness_frames_parallel_windowed(
            vec![
                (40, all_mask, w0_slots, Arc::new(empty.clone())),
                (41, all_mask, w1_slots, Arc::new(empty.clone())),
                (42, all_mask, fwd_slots, Arc::new(empty.clone())),
            ],
            &groups,
            w,
            &par_bands,
            &pool_par,
            4,
            &max_found,
        );
        assert!(
            !windowed_out.iter().any(|&(k, _, _)| k == 40),
            "window 0 frame k=40 < max_found[0]=50 must be early-stopped"
        );
        assert!(
            windowed_out.iter().any(|&(k, _, _)| k == 41),
            "window 1 frame k=41 must NOT be suppressed by window 0"
        );
        assert!(
            windowed_out.iter().any(|&(k, _, _)| k == 42),
            "forward empty-run frame k=42 (slot u8::MAX) must NOT be early-stopped"
        );

        // 4. End-to-end parallel replay exercising coalesced `flush_pretrial` (both long empty
        //    runs and alternating active/empty windows inside a single pretrial chunk) plus early
        //    `priority_worker_active` release on Worker 0 -> 100% bit-exact parity with direct
        //    `Analyzer`.
        let ew = 160_usize;
        let eh = 96_usize;
        let mk_frame = |pts: i64, kind: u8| -> Frame {
            make_yuv8_test_frame(
                ew,
                eh,
                pts,
                |x, y| match kind {
                    0 => {
                        // Non-repeating empty frames (varying dark luminance below threshold)
                        u8::try_from(16 + (pts % 5) * 2).unwrap_or(16)
                    }
                    1 => {
                        if (16..48).contains(&y) && (16..96).contains(&x) {
                            let shift = usize::try_from(pts % 4).unwrap_or(0);
                            if usize::midpoint(x, shift).is_multiple_of(2) {
                                210
                            } else {
                                16
                            }
                        } else {
                            16
                        }
                    }
                    _ => {
                        let shift = usize::try_from(pts % 4).unwrap_or(0);
                        if usize::midpoint(x, shift).is_multiple_of(2) {
                            220
                        } else {
                            16
                        }
                    }
                },
                128,
                128,
            )
        };
        let mut seq = Vec::new();
        let mut pts = 0_i64;
        // Stretch 0 (dominant, triggers priority split): 100 active + 25 inconclusive
        for _ in 0..100 {
            seq.push(mk_frame(pts, 1));
            pts += 1;
        }
        for _ in 0..25 {
            seq.push(mk_frame(pts, 2));
            pts += 1;
        }
        for _ in 0..32 {
            seq.push(mk_frame(pts, 0));
            pts += 1;
        }
        // Stretch 1 (alternating active/empty pretrial bursts + empty run before trial ->
        // exercises coalesced backward windows + forward empty run in `flush_pretrial`!)
        for _ in 0..3 {
            for _ in 0..15 {
                seq.push(mk_frame(pts, 1));
                pts += 1;
            }
            for _ in 0..20 {
                seq.push(mk_frame(pts, 0));
                pts += 1;
            }
        }
        for _ in 0..45 {
            seq.push(mk_frame(pts, 0));
            pts += 1;
        }
        for _ in 0..20 {
            seq.push(mk_frame(pts, 2));
            pts += 1;
        }
        for _ in 0..32 {
            seq.push(mk_frame(pts, 0));
            pts += 1;
        }
        // Stretches 2, 3, 4 (5 stretches total across 3 workers so Worker 0 picks up a second
        // stretch after releasing `priority_worker_active`!)
        for _ in 0..3 {
            for _ in 0..20 {
                seq.push(mk_frame(pts, 1));
                pts += 1;
            }
            for _ in 0..15 {
                seq.push(mk_frame(pts, 2));
                pts += 1;
            }
            for _ in 0..32 {
                seq.push(mk_frame(pts, 0));
                pts += 1;
            }
        }

        let seq_fmt = *seq[0].format();
        let mut direct = Analyzer::new(&all6, ViewingCondition::Default, seq_fmt).unwrap();
        for f in &seq {
            direct.push(f).unwrap();
        }
        let direct_report = direct.finish().unwrap();

        let mut par = ParallelAnalyzer::new(
            &all6,
            ViewingCondition::Default,
            seq_fmt,
            NonZeroUsize::new(12).unwrap(),
            true,
            0,
        )
        .unwrap();
        par.set_pattern_workers(3);
        par.feed(|offer| {
            for (idx, f) in seq.iter().enumerate() {
                let next = seq.get(idx + 1).map(Frame::timestamp);
                assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
            }
        })
        .unwrap();
        par.allow_retry();
        let handled = par.replay_parallel(
            None,
            3,
            || (),
            |(), first, last, _ts, need, emit| {
                for pos in first..=last {
                    if need(pos) {
                        let f = seq[usize::try_from(pos).unwrap()].clone();
                        if !emit(pos, Some(f)) {
                            break;
                        }
                    } else if !emit(pos, None) {
                        break;
                    }
                }
            },
        );
        assert!(
            handled,
            "Wave 229c replay_parallel must handle all stretches"
        );
        let par_report = par.finish(None).unwrap().expect("resolved");
        assert_eq!(
            par_report, direct_report,
            "Wave 229c coalesced flush_pretrial + parallel probe witness + early priority release must match direct Analyzer bit-for-bit"
        );
    }

    #[test]
    fn parallel_replay_worker_count_keeps_multi_worker_allocation() {
        // 4-thread film_speed with 2 independent stretches must allocate 2 workers (never 1).
        assert_eq!(super::replay_worker_count(2, 2, 4), 2);
        // Requesting 4 workers with 4+ stretches allocates all 4 workers.
        assert_eq!(super::replay_worker_count(4, 4, 24), 4);
        assert_eq!(super::replay_worker_count(4, 8, 24), 4);
        // Fewer stretches than requested workers bounds cleanly to the stretch count.
        assert_eq!(super::replay_worker_count(4, 2, 24), 2);
        assert_eq!(super::replay_worker_count(4, 1, 24), 1);
    }
}
