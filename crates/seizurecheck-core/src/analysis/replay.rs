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

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use super::pattern_async::BoundStageSnapshot;
use super::rule_state::{RuleState, frame_pixels};
use super::stages::VideoWide;
use super::{AnalysisError, Analyzer, measure_patterns, track_bounds};
use crate::frame::{Frame, Timestamp};
use crate::pattern::{
    BoundMapStatus, Dropped, MOTION_LOOKBACK, MOTION_WINDOW, OwnedMeasured, Timeline,
    clears_plateau,
};
use crate::rule_set::{CriticalDifference, Interval, RuleSet};
use crate::viewing_condition::ViewingCondition;

#[derive(Clone, Copy)]
pub(super) enum WindowEnd {
    Reading,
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
    photometries: Vec<VideoWide>,
    ever_non_grey: bool,
    /// Per pattern stage: whether it has left its stand-in, and whether it still reads its
    /// peer's stillness and plateau.
    stages: Vec<(bool, bool)>,
}

/// A non-repeated frame after the map history expired. Only the flat stripes still
/// need checking. Keep one candidate and pay for that check only if replay follows.
#[derive(Debug)]
struct Candidate {
    number: u32,
    before: Arc<Restart>,
    planes: Vec<(Arc<Vec<u32>>, CriticalDifference)>,
}

/// A frame waiting for the following picture or for its detailed measurement.
#[derive(Debug)]
struct Entry {
    number: u32,
    reported: bool,
    /// The bound results, or `None` while the frame waits for its detailed patterns.
    bounds: Option<Vec<(Dropped, u64, u64)>>,
}

/// How a detector's stillness witness `(reference, latest)` at `trial_from - 1` is obtained.
#[derive(Clone, Copy, Debug)]
enum TrialWitness {
    /// Exact `(reference, latest)` already proven from Pass 1's map-status history.
    Exact { reference: u32, latest: u32 },
    /// Must run `advance_reference` starting at this 1-based frame (after the last clean gap reset).
    ScanFrom(u32),
}

/// Frames a detailed pattern pass measures again.
#[derive(Debug)]
struct Stretch {
    /// The first frame measured, which is frame 1 or a restart frame.
    from: u32,
    /// What the pass takes over, when it starts after frame 1.
    restart: Option<Arc<Restart>>,
    last_inconclusive: u32,
    /// A later starting point to validate before using its first measurement.
    trial: Option<(u32, Arc<Restart>)>,
    /// Per pattern stage, how to establish the stillness witness before `trial_from`.
    trial_witness: Vec<TrialWitness>,
    /// The frames read for the active pass (trial or exact), from 1 and inclusive.
    read: Option<(u32, u32)>,
    /// The full exact range from `from - 1` through `last_inconclusive + 1`, for retries.
    exact_read: Option<(u32, u32)>,
}

#[derive(Debug)]
struct Run {
    analyzer: Box<Analyzer>,
    kept: Vec<Replayed>,
    expected: u32,
    t_adv_ns: u128,
    t_meas_ns: u128,
    t_photo_ns: u128,
    t_check_ns: u128,
    n_adv: u32,
    n_meas: u32,
    n_check: u32,
    n_known_empty: u32,
    n_stage_scans: u32,
}

/// The reference phase at the trailing edge of the source picture window.
#[derive(Debug)]
struct Checkpoint {
    from: u32,
    next: u32,
    work: Box<Analyzer>,
}

/// The bound results held back and what is needed to measure the inconclusive frames.
#[derive(Debug)]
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
    failed: bool,
    retry: bool,
    exact: bool,
    recent: VecDeque<(u32, Arc<Restart>)>,
    /// Per pattern stage, the Pass-1 map emptiness status of frame `n` at index `n - 1`.
    stage_status: Vec<Vec<BoundMapStatus>>,
}

impl Ledger {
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

    /// Keep a 32-frame history only if it can avoid a replay at least eight
    /// times as long. A stretch we already have to replay still needs its past.
    pub(super) fn worth_probing(&self, number: u32) -> bool {
        let from = self
            .candidate
            .as_ref()
            .map(|c| c.number)
            .or_else(|| self.restart.as_ref().map(|r| r.0))
            .unwrap_or(1);
        number.saturating_sub(from) >= 224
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

    fn note_inconclusive(
        &mut self,
        number: u32,
    ) {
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
        // Leave room for a gap in every tile and two full turn memories.
        // The check below decides whether the actual history was sufficient.

        let trial = if number > from + 400 {
            self.recent
                .iter()
                .rev()
                .find(|(k, _)| *k + 132 <= number)
                .cloned()
        } else {
            None
        };
        self.stretches.push(Stretch {
            trial,
            trial_witness: Vec::new(),
            from,
            restart,
            last_inconclusive: number,
            read: None,
            exact_read: None,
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
            failed: false,
            retry: false,
            exact: true,
            recent: VecDeque::new(),
            stage_status: vec![Vec::new(); self.patterns.len()],
        }));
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
    ) {
        let Some(ledger) = self.ledger.as_deref_mut() else {
            return;
        };
        let timeline = self
            .timeline
            .as_ref()
            .expect("timeline holds every submitted frame");
        let active = self
            .patterns
            .iter()
            .zip(snapshots)
            .filter_map(|(stage, snap)| stage.detector.as_ref().map(|d| (stage, d, snap)));
        if let Some(before) = ledger.previous.as_ref()
            && self.format.width <= 1920
            && self.format.height <= 1080
            && self.format.bit_depth.bits() == 8
            && active.clone().all(|(_, _, snap)| !snap.repeated)
        {
            ledger.recent.push_back((number, Arc::clone(before)));
        }
        if ledger.stage_status.len() < self.patterns.len() {
            ledger
                .stage_status
                .resize_with(self.patterns.len(), Vec::new);
        }
        let prev_idx = number.checked_sub(2).and_then(|i| usize::try_from(i).ok());
        let prev_waits = number > 1 && ledger.waits_for(number - 1);
        for (idx, (stage, snap)) in self.patterns.iter().zip(snapshots).enumerate() {
            let det = stage.detector.as_ref().or_else(|| {
                stage
                    .stand_in
                    .and_then(|s| self.patterns[s.index].detector.as_ref())
            });
            let status = det.map_or(BoundMapStatus::Unknown, |d| d.bound_map_status(number));
            let hist = &mut ledger.stage_status[idx];
            // If this frame is NOT a repeat of frame `number - 1`, frame `number - 1`'s
            // `last_dropped` can never be reused by `can_reuse_map`, so an `EmptyWithDrop`
            // frame that Pass 1 already certified (`!waits_for`) is safe to clear directly.
            if !snap.repeated
                && let Some(pi) = prev_idx
                && hist.get(pi) == Some(&BoundMapStatus::EmptyWithDrop)
                && !prev_waits
            {
                hist[pi] = BoundMapStatus::EmptyZeroDrop;
            }
            let target_len = usize::try_from(number).expect("frame fits in usize");
            if hist.len() < target_len {
                hist.resize(target_len, BoundMapStatus::Unknown);
            }
            hist[target_len - 1] = status;
        }
        while ledger
            .recent
            .front()
            .is_some_and(|(k, _)| *k + 256 < number)
        {
            ledger.recent.pop_front();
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
                let planes: Vec<_> = active
                    .filter_map(|(stage, _, snap)| {
                        let critical = stage.key.critical_difference;
                        critical
                            .has_possible_edge(snap.range.0, snap.range.1)
                            .then(|| (Arc::clone(&snap.luminance), critical))
                    })
                    .collect();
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
                    .all(|(plane, critical)| clears_plateau(plane, *critical, &self.bands))
            {
                ledger.restart = Some((candidate.number, candidate.before));
            }
        }
        // An inconclusive repeat can establish a hold on the preceding picture.
        // Include that picture in replay from the same restart as the repeat.
        ledger.release_previous(!certified && snapshots.iter().any(|snap| snap.repeated));
        ledger.previous = after;
    }

    // The clock of the stillness test survives a long shot. Advance it
    // before the oldest pictures leave memory, using the same witnesses
    // as ordinary replay. Unknown maps stay in the exposure window.
    fn roll_phase(&mut self, pictures: &VecDeque<Arc<Frame>>, oldest: u32) -> Option<()> {
        if pictures.len() < 256
            || self.format.width > 1920
            || self.format.height > 1080
            || self.format.bit_depth.bits() != 8
        {
            return None;
        }
        let timeline = self.timeline.as_ref()?;
        let ledger = self.ledger.as_mut()?;
        if ledger.failed || ledger.retry {
            return None;
        }
        // A newer clean restart supersedes any pictures about to expire.
        if ledger.stretches.is_empty()
            && ledger
                .restart
                .as_ref()
                .is_none_or(|(n, _)| *n < oldest + 48)
            && let Some(c) = ledger.candidate.take()
            && c.planes
                .iter()
                .all(|(plane, critical)| clears_plateau(plane, *critical, &self.bands))
        {
            ledger.restart = Some((c.number, c.before));
        }
        let from = ledger.stretches.first().map_or_else(
            || ledger.restart.as_ref().map_or(1, |(n, _)| *n),
            |s| s.from,
        );
        if ledger.phase.as_ref().is_some_and(|p| p.from != from) {
            ledger.phase = None;
        }
        let stop = oldest + 48;
        if from >= stop {
            return None;
        }
        if ledger.phase.is_none() {
            if from < oldest {
                return None;
            }
            let mut work =
                Box::new(Self::new(&ledger.rule_sets, ledger.viewing_condition, self.format).ok()?);
            work.bands = Arc::clone(&self.bands);
            // A detector can leave its stand-in after these pictures expire.
            // Keep a phase per detector key, including those still represented.
            for i in 0..work.patterns.len() {
                if let Some(other) = work.patterns[i].stand_in {
                    let mut detector = work.patterns[other.index].detector.clone()?;
                    detector.key = work.patterns[i].key;
                    work.patterns[i].detector = Some(detector);
                }
                work.patterns[i].detector.as_mut()?.trial(u32::MAX);
            }
            ledger.phase = Some(Checkpoint {
                from,
                next: from,
                work,
            });
        }
        let phase = ledger.phase.as_mut()?;
        let work = &mut phase.work;
        while phase.next < stop {
            let n = phase.next;
            let frame = pictures.get(n.checked_sub(oldest)? as usize)?;
            if frame.timestamp() != timeline.timestamp(n) || *frame.format() != self.format {
                ledger.phase = None;
                return None;
            }

            for (i, stage) in work.patterns.iter_mut().enumerate() {
                let photo = &work.photometries[stage.key.photometry];
                stage.detector.as_mut()?.advance_reference(
                    n,
                    Arc::clone(frame),
                    None,
                    ledger
                        .stage_status
                        .get(i)
                        .and_then(|v| v.get(n as usize - 1))
                        .copied()
                        .unwrap_or(BoundMapStatus::Unknown),
                    timeline,
                    &work.bands,
                    &mut work.pattern_staging,
                    &photo.photometer,
                );
            }
            phase.next += 1;
        }
        Some(())
    }

    fn resume_phase(&self, oldest: u32) -> Option<Run> {
        let ledger = self.ledger.as_ref()?;
        let stretch = ledger.stretches.first()?;
        let phase = ledger.phase.as_ref()?;
        let (trial, _) = stretch.trial.as_ref()?;
        if phase.from != stretch.from || phase.next < oldest || phase.next >= *trial {
            return None;
        }
        let mut analyzer = Box::new(self.fresh_pattern_pass(ledger, stretch)?);
        for (stage, prior) in analyzer.patterns.iter_mut().zip(&phase.work.patterns) {
            if let Some(detector) = stage.detector.as_mut() {
                detector.copy_phase(prior.detector.as_ref()?)?;
            }
        }
        Some(Run {
            analyzer,
            expected: phase.next,
            kept: Vec::new(),
            t_adv_ns: 0,
            t_meas_ns: 0,
            t_photo_ns: 0,
            t_check_ns: 0,
            n_adv: 0,
            n_meas: 0,
            n_check: 0,
            n_known_empty: 0,
            n_stage_scans: 0,
        })
    }

    /// Replay frames before they leave the window. An open stretch keeps
    /// its detector until a later restart rules out further extensions.
    pub(super) fn use_window(
        &mut self,
        pictures: &VecDeque<Arc<Frame>>,
        end: WindowEnd,
        capture: &mut dyn FnMut(u64, &Frame),
    ) {
        let Some(timeline) = &self.timeline else {
            return;
        };
        let frames = timeline.frames();
        let Ok(buffered) = u32::try_from(pictures.len()) else {
            return;
        };
        let Some(earlier) = frames.checked_sub(buffered) else {
            return;
        };
        let oldest = earlier + 1;
        if matches!(end, WindowEnd::Reading) {
            self.roll_phase(pictures, oldest);
        }
        loop {
            let Some(ledger) = self.ledger.as_mut() else {
                return;
            };
            if ledger.failed {
                return;
            }
            let Some(stretch) = ledger.stretches.first() else {
                return;
            };
            let first = stretch.from.saturating_sub(1).max(1);
            let last = (stretch.last_inconclusive + 1).min(frames);
            let closed = matches!(end, WindowEnd::Finished(_))
                || ledger.stretches.len() > 1
                || ledger
                    .restart
                    .as_ref()
                    .is_some_and(|(at, _)| *at > stretch.last_inconclusive + 2);
            let start = ledger.run.as_ref().map_or(first, |run| run.expected);
            if start < oldest {
                if ledger.run.is_some() {
                    ledger.run = None;
                    return;
                }
                ledger.exact = false;
                let Some(resumed) = self.resume_phase(oldest) else {
                    return;
                };
                self.ledger.as_mut().unwrap().run = Some(resumed);
                continue;
            }
            if !closed && start > oldest + 64 {
                return;
            }
            let last = if !closed && last + 40 >= frames {
                stretch.last_inconclusive.min(frames.saturating_sub(1))
            } else {
                last
            };
            if let WindowEnd::Finished(stated) = end {
                ledger.stated = stated;
            }
            ledger.stretches[0].read = Some((first, if closed { last } else { u32::MAX }));
            ledger.exact = false;
            for n in start..=last {
                let offset = (n - oldest) as usize;
                self.replay(n, &pictures[offset]);
                if self.ledger.as_ref().is_some_and(|l| l.failed || l.retry) {
                    break;
                }
                for k in [n - 1, n] {
                    if k >= oldest
                        && (k < n || (closed && k == frames))
                        && self
                            .rules
                            .iter()
                            .filter_map(|r| r.pattern.as_ref())
                            .any(|p| p.recent_starts().any(|v| v == k))
                    {
                        capture(u64::from(k - 1), &pictures[(k - oldest) as usize]);
                    }
                }
            }
            let ledger = self.ledger.as_mut().unwrap();
            if ledger.retry {
                ledger.retry = false;
                ledger.stretches[0].trial = None;
                continue;
            }
            if ledger.failed {
                return;
            }
            if !closed && (last > oldest + 64 || !ledger.backlog.is_empty()) {
                return;
            }
            ledger.stretches.remove(0);
            ledger.run = None;
            ledger.next = 0;
        }
    }

    /// The stretches of frames to read again, from 1 and inclusive. `stated` is when the
    /// last frame stops being shown, where the file states it.
    pub(super) fn replay_stretches(&mut self, stated: Option<Timestamp>) -> Vec<(u32, u32)> {
        self.flush_async_pattern_bounds();
        let Some(timeline) = self.timeline.as_ref() else {
            return Vec::new();
        };
        let frames = timeline.frames();
        let stage_gaps: Vec<Interval> = self
            .patterns
            .iter()
            .map(|stage| stage.key.time_on_screen)
            .collect();
        let Some(ledger) = self.ledger.as_deref_mut() else {
            return Vec::new();
        };
        ledger.stated = stated;
        let use_trial = !ledger.exact;
        let stage_status = &ledger.stage_status;
        let res: Vec<_> = ledger
            .stretches
            .iter_mut()
            .map(|stretch| {
                let exact_read = (
                    stretch.from.saturating_sub(1).max(1),
                    (stretch.last_inconclusive + 1).min(frames),
                );
                stretch.exact_read = Some(exact_read);
                let mut read = exact_read;
                stretch.trial_witness.clear();
                if use_trial && let Some((trial_from, _)) = &stretch.trial {
                    let trial_from = *trial_from;
                    let mut earliest_needed = trial_from;
                    for (s, &gap_span) in stage_gaps.iter().enumerate() {
                        let witness = compute_trial_witness(
                            stage_status.get(s).map_or(&[], Vec::as_slice),
                            stretch.from,
                            trial_from,
                            timeline,
                            gap_span,
                        );
                        if let TrialWitness::ScanFrom(start_s) = witness {
                            earliest_needed = earliest_needed.min(start_s);
                        }
                        stretch.trial_witness.push(witness);
                    }
                    read = (
                        earliest_needed.saturating_sub(1).max(1),
                        (stretch.last_inconclusive + 1).min(frames),
                    );
                }
                stretch.read = Some(read);
                if std::env::var_os("PSE_DIAG").is_some() { eprintln!(
                    "[diag] stretch from={} trial={:?} witness={:?} last_inc={} read={:?} exact_read={:?} total_frames={}",
                    stretch.from,
                    stretch.trial.as_ref().map(|(k, _)| *k),
                    stretch.trial_witness,
                    stretch.last_inconclusive,
                    read,
                    exact_read,
                    frames
                ); }
                read
            })
            .collect();
        let inc_count = ledger.backlog.iter().filter(|e| e.bounds.is_none()).count();
        if std::env::var_os("PSE_DIAG").is_some() {
            eprintln!(
                "[diag] inconclusive_frames={inc_count} backlog={}",
                ledger.backlog.len()
            );
        }
        res
    }

    /// Takes frame `number` again, for a stretch of [`Self::replay_stretches`].
    pub(super) fn replay(&mut self, number: u32, frame: &Frame) {
        let Some(mut ledger) = self.ledger.take() else {
            return;
        };
        if !ledger.failed && !ledger.retry && self.replay_into(&mut ledger, number, frame).is_none()
        {
            ledger.failed = true;
            ledger.run = None;
        }
        self.ledger = Some(ledger);
        self.drain_ledger();
    }

    #[expect(
        clippy::too_many_lines,
        reason = "each replay step validates the next frame and commits its patterns together"
    )]
    fn replay_into(&self, ledger: &mut Ledger, number: u32, frame: &Frame) -> Option<()> {
        let timeline = self.timeline.as_ref()?;
        let frames = timeline.frames();
        if number == 0 || number > frames || frame.timestamp() != timeline.timestamp(number) {
            return None;
        }
        let stretch = ledger.stretches.get(ledger.next)?;
        let (first, last) = stretch.read?;
        if !(first..=last).contains(&number) {
            return None;
        }
        if ledger.run.is_none() {
            if number != first {
                return None;
            }
            let t_init = std::time::Instant::now();
            let analyzer = self.fresh_pattern_pass(ledger, stretch)?;
            if std::env::var_os("PSE_DIAG").is_some() {
                eprintln!(
                    "[diag] fresh_pattern_pass={}ms",
                    t_init.elapsed().as_millis()
                );
            }
            ledger.run = Some(Run {
                analyzer: Box::new(analyzer),
                kept: Vec::new(),
                expected: first,
                t_adv_ns: 0,
                t_meas_ns: 0,
                t_photo_ns: 0,
                t_check_ns: 0,
                n_adv: 0,
                n_meas: 0,
                n_check: 0,
                n_known_empty: 0,
                n_stage_scans: 0,
            });
        }
        let needs_area = ledger.waits_for(number - 1);
        let stage_status = &ledger.stage_status;
        let status_at = |s: usize| -> BoundMapStatus {
            number
                .checked_sub(1)
                .and_then(|i| usize::try_from(i).ok())
                .and_then(|i| stage_status.get(s).and_then(|v| v.get(i)))
                .copied()
                .unwrap_or(BoundMapStatus::Unknown)
        };
        let run = ledger.run.as_mut()?;
        if run.expected != number || frame.format() != &self.format {
            return None;
        }
        run.expected += 1;
        let mut measures = number >= stretch.from;
        if !ledger.exact
            && let Some((from, _)) = &stretch.trial
            && number < *from
        {
            if measures {
                let t0 = std::time::Instant::now();
                let work = &mut *run.analyzer;
                let any_needs_adv = work.patterns.iter().enumerate().any(|(s, stage)| {
                    stage.detector.is_some()
                        && match stretch.trial_witness.get(s) {
                            Some(&TrialWitness::Exact { .. }) => false,
                            Some(&TrialWitness::ScanFrom(start_s)) => number >= start_s,
                            None => true,
                        }
                });
                if any_needs_adv {
                    let frame_arc = Arc::new(frame.clone());
                    let stage_count = work.patterns.len();
                    work.replay_staging
                        .resize_with(stage_count, crate::pattern::Staging::default);
                    let needs_adv: Vec<bool> = (0..stage_count)
                        .map(|s| {
                            work.patterns[s].detector.is_some()
                                && match stretch.trial_witness.get(s) {
                                    Some(&TrialWitness::Exact { .. }) => false,
                                    Some(&TrialWitness::ScanFrom(start_s)) => number >= start_s,
                                    None => true,
                                }
                        })
                        .collect();
                    // Pre-convert the current frame once across every photometry needed by
                    // stages triggering a witness check on this frame.
                    let mut photo_slot: Vec<Option<usize>> = vec![None; work.photometries.len()];
                    let mut needed_photos = Vec::new();
                    for (s, stage) in work.patterns.iter().enumerate() {
                        if !needs_adv[s] {
                            continue;
                        }
                        if stage.detector.as_ref().is_some_and(|d| {
                            d.will_test_current_frame(number, status_at(s), timeline)
                        }) {
                            let pi = stage.key.photometry;
                            if photo_slot[pi].is_none() {
                                photo_slot[pi] = Some(needed_photos.len());
                                needed_photos.push(&work.photometries[pi].photometer);
                            }
                        }
                    }
                    let precomputed =
                        crate::pattern::witness_multi(frame, &needed_photos, &work.bands);
                    let photometries = &work.photometries;
                    let bands = &work.bands;
                    let jobs: Vec<_> = work
                        .patterns
                        .iter_mut()
                        .zip(work.replay_staging.iter_mut())
                        .enumerate()
                        .filter(|(s, _)| needs_adv[*s])
                        .collect();
                    bands.run(jobs, |(s, (stage, staging))| {
                        let d = stage.detector.as_mut().expect("active stage");
                        let pi = stage.key.photometry;
                        let photo = &photometries[pi];
                        let pre = photo_slot[pi].map(|slot| &precomputed[slot]);
                        d.advance_reference(
                            number,
                            Arc::clone(&frame_arc),
                            pre,
                            status_at(s),
                            timeline,
                            bands,
                            staging,
                            &photo.photometer,
                        );
                    });
                }
                run.t_adv_ns += t0.elapsed().as_nanos();
                run.n_adv += 1;
            }
            if number + 1 < *from {
                return Some(());
            }
            // Entering `trial_from` next: re-sync any detached peer stage whose trial
            // `(reference, latest)` matches its peer, since both start with fresh empty
            // `stillness` and `plateau`.
            let work = &mut *run.analyzer;
            for s in 0..work.patterns.len() {
                if let Some(peer) = work.patterns[s].peer
                    && work.patterns[s].detector.is_some()
                    && let (Some(a), Some(b)) =
                        (
                            work.patterns[s].detector.as_ref().and_then(
                                crate::pattern::PatternDetector::trial_reference_and_latest,
                            ),
                            work.patterns[peer.index].detector.as_ref().and_then(
                                crate::pattern::PatternDetector::trial_reference_and_latest,
                            ),
                        )
                    && a == b
                {
                    work.patterns[s].synced_with_peer = true;
                }
            }
            measures = false;
        }
        if measures && !needs_area {
            for stage in &mut run.analyzer.patterns {
                if let Some(detector) = stage.detector.as_mut() {
                    detector.skip_area();
                }
            }
        }
        let known_empty: Vec<bool> = (0..run.analyzer.patterns.len())
            .map(|s| status_at(s) == BoundMapStatus::EmptyZeroDrop)
            .collect();
        if measures {
            for &ke in &known_empty {
                run.n_stage_scans += 1;
                if ke {
                    run.n_known_empty += 1;
                }
            }
        }
        let (dt_photo, dt_check) = run
            .analyzer
            .analyse_patterns(frame, measures.then_some(&mut run.kept), Some(&known_empty))
            .ok()?;
        if measures {
            run.t_photo_ns += dt_photo;
            run.t_check_ns += dt_check;
            run.n_check += 1;
        } else {
            run.t_meas_ns += dt_photo;
            run.n_meas += 1;
        }
        // The next frame releases this measurement. Reject an uncertain
        // history before that happens, leaving all its entries in the ledger.
        if !ledger.exact && ledger.backlog.front().is_some_and(|e| e.number == number) {
            let valid = run
                .analyzer
                .patterns
                .iter()
                .filter_map(|s| s.detector.as_ref())
                .all(|d| d.validated(number, timeline));
            if !valid {
                if std::env::var_os("PSE_DIAG").is_some() {
                    eprintln!("[diag] trial FAILED validation at frame {number}");
                }
                ledger.retry = true;
                ledger.run = None;
                return Some(());
            }
        }
        if number == last && number == frames {
            run.analyzer
                .end_patterns(ledger.stated, &mut run.kept)
                .ok()?;
        }
        for replayed in std::mem::take(&mut run.kept) {
            if let Some(measured) = replayed.number()
                && ledger.waits_for(measured)
            {
                ledger.replayed.insert(measured, replayed);
            }
        }
        if number == last {
            if let Some(run) = ledger.run.take() {
                if std::env::var_os("PSE_DIAG").is_some() {
                    eprintln!(
                        "[diag] stretch done: n_adv={} ({}ms) n_meas={} ({}ms) n_check={} (photo={}ms check={}ms) known_empty={}/{}",
                        run.n_adv,
                        run.t_adv_ns / 1_000_000,
                        run.n_meas,
                        run.t_meas_ns / 1_000_000,
                        run.n_check,
                        run.t_photo_ns / 1_000_000,
                        run.t_check_ns / 1_000_000,
                        run.n_known_empty,
                        run.n_stage_scans,
                    );
                }
                crate::pattern::diag_prof::dump_and_reset();
            }
            ledger.next += 1;
        }
        Some(())
    }

    /// Prepare the detailed pass at the chosen start with its original photometry.
    fn fresh_pattern_pass(&self, ledger: &Ledger, stretch: &Stretch) -> Option<Self> {
        let mut fresh = Self::new(&ledger.rule_sets, ledger.viewing_condition, self.format).ok()?;
        fresh.bands = Arc::clone(&self.bands);
        let timeline = self.timeline.as_ref()?;
        if !ledger.exact
            && let Some((from, restart)) = &stretch.trial
        {
            fresh.take_over(restart)?;
            fresh.timeline = Some(timeline.first(*from - 1));
            for (s, stage) in fresh.patterns.iter_mut().enumerate() {
                if let Some(d) = &mut stage.detector {
                    if stage.peer.is_some() {
                        stage.plateau_synced_with_peer = true;
                    }
                    match stretch.trial_witness.get(s) {
                        Some(&TrialWitness::Exact { reference, latest }) => {
                            d.trial_with_reference(*from, reference, latest);
                        }
                        _ => d.trial(*from),
                    }
                }
            }
        } else {
            if let Some(restart) = &stretch.restart {
                fresh.take_over(restart)?;
            }
            // In a fresh exact pass from a clean restart frame, every detached stage
            // starts with empty `stillness` and `plateau` identical to its peer.
            for s in 0..fresh.patterns.len() {
                if fresh.patterns[s].detector.is_some() && fresh.patterns[s].peer.is_some() {
                    fresh.patterns[s].synced_with_peer = true;
                    fresh.patterns[s].plateau_synced_with_peer = true;
                }
            }
            fresh.timeline = Some(timeline.first(stretch.from - 1));
        }
        Some(fresh)
    }

    pub(super) fn allow_retry(&mut self) {
        if let Some(ledger) = &mut self.ledger {
            ledger.exact = false;
        }
    }

    pub(super) fn replay_needs_retry(&self) -> bool {
        self.ledger.as_ref().is_some_and(|ledger| ledger.retry)
    }

    pub(super) fn retry_stretches(&mut self) -> Vec<(u32, u32)> {
        let Some(ledger) = self.ledger.as_mut() else {
            return vec![];
        };
        if !ledger.retry {
            return vec![];
        }
        ledger.retry = false;
        ledger.exact = true;
        ledger.stretches[ledger.next..]
            .iter_mut()
            .filter_map(|s| {
                s.read = s.exact_read;
                s.exact_read
            })
            .collect()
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
            self.patterns[index].plateau_synced_with_peer = synced;
        }
        Some(())
    }

    /// Measures `frame` and, with `kept`, scans it for patterns and keeps the patterns of the
    /// frame before there.
    fn analyse_patterns(
        &mut self,
        frame: &Frame,
        kept: Option<&mut Vec<Replayed>>,
        known_empty: Option<&[bool]>,
    ) -> Result<(u128, u128), AnalysisError> {
        let position = self.frames;
        if *frame.format() != self.format {
            return Err(AnalysisError::FormatChanged { frame: position });
        }
        let number = self
            .clock
            .advance(frame.timestamp())
            .map_err(|_| AnalysisError::TimestampNotIncreasing { frame: position })?;
        let keep_from = self.oldest_frame_reached();
        let t0 = std::time::Instant::now();
        if !self.measure_pattern_replay(frame, number) {
            self.measure(frame, number, keep_from);
        }
        let dt_photo = t0.elapsed().as_nanos();
        let t1 = std::time::Instant::now();
        if let Some(kept) = kept {
            self.check_patterns_keeping(frame.timestamp(), Some(kept), known_empty);
        }
        let dt_check = t1.elapsed().as_nanos();
        self.frames += 1;
        Ok((dt_photo, dt_check))
    }

    /// Ends the video as [`Self::finish_at`] does and keeps the patterns of the last frame.
    fn end_patterns(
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

    /// Hands the held-back results to the rule sets in frame order, up to the first frame
    /// that still waits for its detailed patterns.
    pub(super) fn drain_ledger(&mut self) {
        let Some(ledger) = self.ledger.as_deref_mut() else {
            return;
        };
        let pixels = frame_pixels(self.frame);
        while let Some(entry) = ledger.backlog.front() {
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

    /// Whether every held-back result reached the rule sets. Drops what the replay kept.
    pub(super) fn settle_replay(&mut self) -> bool {
        self.flush_async_pattern_bounds();
        if let Some(ledger) = self.ledger.as_mut() {
            ledger.release_previous(false);
        }
        self.drain_ledger();
        self.ledger
            .take()
            .is_none_or(|ledger| !ledger.failed && ledger.backlog.is_empty())
    }
}

/// Simulates `jump.rs`'s stillness witness `(reference, latest)` over `from..trial_from` using
/// the Pass-1 per-frame map status history. Returns `Exact` when every `held(gap)` decision
/// after the last clean gap reset (and `latest` entering `trial_from`) is uniquely determined;
/// otherwise returns `ScanFrom(last_clean_reset)` so only the ambiguous suffix needs decoding.
fn compute_trial_witness(
    statuses: &[BoundMapStatus],
    from: u32,
    trial_from: u32,
    timeline: &Timeline,
    gap_span: Interval,
) -> TrialWitness {
    let mut definite_latest = 0_u32;
    let mut possible_latest = 0_u32;
    let mut reference = 0_u32;
    let mut exact_known = true;
    let mut last_clean_reset = from;
    for k in from..trial_from {
        let status = k
            .checked_sub(1)
            .and_then(|i| usize::try_from(i).ok())
            .and_then(|i| statuses.get(i))
            .copied()
            .unwrap_or(BoundMapStatus::Unknown);
        match status {
            BoundMapStatus::NonEmpty => {
                definite_latest = k;
                possible_latest = k;
            }
            BoundMapStatus::Unknown => {
                possible_latest = k;
            }
            BoundMapStatus::EmptyZeroDrop | BoundMapStatus::EmptyWithDrop => {}
        }
        let gap = timeline.oldest_within(k, gap_span);
        let turn = timeline.oldest_within(k, MOTION_LOOKBACK);
        let def_held = definite_latest != 0 && definite_latest + 1 >= gap;
        let pos_held = possible_latest != 0 && possible_latest + 1 >= gap;
        if !pos_held {
            reference = 0;
            exact_known = true;
            last_clean_reset = k + 1;
        } else if def_held {
            if exact_known && reference < turn {
                reference = k;
            }
        } else {
            exact_known = false;
        }
    }
    let next_gap = timeline.oldest_within(trial_from, gap_span);
    if possible_latest > definite_latest && possible_latest + 1 >= next_gap {
        exact_known = false;
    }
    if exact_known {
        TrialWitness::Exact {
            reference,
            latest: definite_latest,
        }
    } else {
        TrialWitness::ScanFrom(last_clean_reset)
    }
}
