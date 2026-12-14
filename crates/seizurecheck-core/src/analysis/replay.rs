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
use std::sync::{Arc, Mutex};
use std::thread;

use super::pattern_async::BoundStageSnapshot;
use super::rule_state::{RuleState, frame_pixels};
use super::stages::VideoWide;
use super::{AnalysisError, Analyzer, measure_patterns, track_bounds};
use crate::bands::Bands;
use crate::frame::{Frame, FrameFormat, Timestamp};
use crate::pattern::{Dropped, MOTION_WINDOW, OwnedMeasured, Timeline, clears_plateau};
use crate::rule_set::{CriticalDifference, RuleSet};
use crate::viewing_condition::ViewingCondition;

/// Builds a fresh detailed pattern analyzer for one replay stretch using the caller-supplied
/// thread pool `bands`. When `trial` is `Some((from, restart))`, starts a validated trial pass
/// from `from` instead of `stretch.from`.
fn fresh_pattern_pass_for(
    rule_sets: &[RuleSet],
    viewing_condition: ViewingCondition,
    format: FrameFormat,
    timeline: &Timeline,
    stretch: &Stretch,
    trial: Option<&(u32, Arc<Restart>)>,
    bands: Arc<Bands>,
) -> Option<Analyzer> {
    let mut fresh = Analyzer::new(rule_sets, viewing_condition, format).ok()?;
    fresh.bands = bands;
    if let Some((from, restart)) = trial {
        fresh.take_over(restart)?;
        fresh.timeline = Some(timeline.first(*from - 1));
        for stage in &mut fresh.patterns {
            if let Some(d) = &mut stage.detector {
                d.trial(*from);
            }
        }
    } else {
        if let Some(restart) = &stretch.restart {
            fresh.take_over(restart)?;
        }
        fresh.timeline = Some(timeline.first(stretch.from - 1));
    }
    Some(fresh)
}

/// Computes per-stage safe starting frames and the latest safe decode start (`<= trial_from - 1`)
/// for a trial pass starting at `trial_from`. Simulates `advance_reference`'s `latest`/`recent`
/// window using Pass 1's `presence` bits (plus any stretch-local witnessed entries), resetting
/// whenever a full `time_on_screen` gap of empty frames erases all earlier stillness state.
/// Returns `None` if an un-erased unknown-presence frame requires `witness(&frame)`.
fn trial_prefix_start(
    timeline: &Timeline,
    patterns: &[super::PatternStage],
    presence: &[u16],
    local_presence: Option<&BTreeMap<u32, u16>>,
    stretch_from: u32,
    trial_from: u32,
) -> Option<(Vec<u32>, u32)> {
    if patterns.len() > 8 {
        return None;
    }
    let default_start = trial_from.checked_sub(1)?;
    if default_start <= stretch_from {
        return None;
    }
    let mut safe_froms = vec![stretch_from; patterns.len()];
    let mut start = default_start;
    for (i, stage) in patterns.iter().enumerate() {
        if stage.detector.is_none() && stage.stand_in.is_none() {
            continue;
        }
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
                return None;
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
            return None;
        }
        safe_froms[i] = safe_from;
    }
    (start > stretch_from).then_some((safe_froms, start))
}

#[derive(Clone, Copy)]
pub(super) enum WindowEnd {
    Reading,
    Finished(Option<Timestamp>),
}

/// What the bound pass asked the detailed pass to do again, for the tests that compare a
/// replay with an uninterrupted pass. The figures are the evidence issue 702 asks for:
/// how many frames had an inconclusive bound, how many restart points the pass accepted
/// and how many frames it read again.
#[cfg(test)]
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct ReplayCounts {
    /// Frames whose bound was inconclusive.
    pub(super) inconclusive: u64,
    /// Restart points a fresh detailed pass started from.
    pub(super) restarts: u64,
    /// Stretches a detailed pass read again.
    pub(super) stretches: u64,
    /// Frames a detailed pass measured again, including the picture before each stretch.
    pub(super) replayed: u64,
}

#[cfg(test)]
impl ReplayCounts {
    pub(super) fn merge(&mut self, other: Self) {
        self.inconclusive += other.inconclusive;
        self.restarts += other.restarts;
        self.stretches += other.stretches;
        self.replayed += other.replayed;
    }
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
}

#[derive(Debug)]
struct Run {
    analyzer: Box<Analyzer>,
    kept: Vec<Replayed>,
    expected: u32,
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
    /// Effective final timestamp used by a completed detailed measurement.
    measured_end: Option<i128>,
    failed: bool,
    /// Two bits per stage and picture record empty maps and known sightings.
    presence: Vec<u16>,
    retry: bool,
    exact: bool,
    recent: VecDeque<(u32, Arc<Restart>)>,
    /// What the bounds asked the detailed pass to measure again, for the tests.
    #[cfg(test)]
    counts: ReplayCounts,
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

    fn note_inconclusive(&mut self, number: u32) {
        #[cfg(test)]
        {
            self.counts.inconclusive += 1;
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
        });
        #[cfg(test)]
        {
            self.counts.stretches += 1;
        }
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
            measured_end: None,
            failed: false,
            presence: Vec::new(),
            retry: false,
            exact: true,
            recent: VecDeque::new(),
            #[cfg(test)]
            counts: ReplayCounts::default(),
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
        while ledger
            .recent
            .front()
            .is_some_and(|(k, _)| *k + 1_100 < number)
        {
            ledger.recent.pop_front();
        }
        let mut presence = 0;
        for (i, stage) in self.patterns.iter().take(8).enumerate() {
            if let Some(detector) =
                &self.patterns[stage.stand_in.map_or(i, |other| other.index)].detector
                && let Some(mapped) = detector.bound_presence(number)
            {
                presence |= (1 + u16::from(mapped)) << (i * 2);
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
                    #[cfg(test)]
                    {
                        ledger.counts.restarts += 1;
                    }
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
                #[cfg(test)]
                {
                    ledger.counts.restarts += 1;
                }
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
            #[cfg(test)]
            {
                ledger.counts.restarts += 1;
            }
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
            let bits = ledger.presence.get(n as usize).copied().unwrap_or(0);
            for (i, stage) in work.patterns.iter_mut().enumerate() {
                let photo = &work.photometries[stage.key.photometry];
                stage.detector.as_mut()?.advance_reference(
                    n,
                    match if i < 8 { (bits >> (2 * i)) & 3 } else { 0 } {
                        1 => Ok(false),
                        2 => Ok(true),
                        _ => Err(Arc::clone(frame)),
                    },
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
        let (trial, _) = stretch.trials.first()?;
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
        let Some(ledger) = &mut self.ledger else {
            return;
        };
        // A window can retry from retained pictures without a second read.
        // A caller supplying pictures must opt into retries separately.
        let exact = ledger.exact;
        ledger.exact = false;
        self.read_window(pictures, end, capture);
        if let Some(ledger) = &mut self.ledger {
            ledger.exact = exact;
        }
    }

    pub(super) fn release_window(&mut self) {
        if let Some(ledger) = &mut self.ledger {
            ledger.phase = None;
            ledger.run = None;
        }
    }

    fn read_window(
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
                if !ledger.stretches[0].trials.is_empty() {
                    ledger.stretches[0].trials.remove(0);
                }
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

    /// Returns the latest safe start frame when `stretch` has a trial start whose earlier
    /// `stretch.from .. start` prefix can advance reference state in memory from Pass 1's
    /// recorded presence bits without decoding those earlier frames.
    fn trial_prefix_end(&self, ledger: &Ledger, stretch: &Stretch) -> Option<u32> {
        if ledger.exact {
            return None;
        }
        let timeline = self.timeline.as_ref()?;
        let (trial_from, _) = stretch.trials.first()?;
        trial_prefix_start(
            timeline,
            &self.patterns,
            &ledger.presence,
            None,
            stretch.from,
            *trial_from,
        )
        .map(|(_, start)| start)
    }

    /// The stretches of frames to read again, from 1 and inclusive. `stated` is when the
    /// last frame stops being shown, where the file states it.
    pub(super) fn replay_stretches(&mut self, stated: Option<Timestamp>) -> Vec<(u32, u32)> {
        self.flush_async_pattern_bounds();
        self.release_window();
        let frames = self.timeline.as_ref().map_or(0, Timeline::frames);
        let Some(mut ledger) = self.ledger.take() else {
            return Vec::new();
        };
        ledger.stated = stated;
        // An open window can have processed only the start of a stretch.
        // The caller gets the whole range, including the preceding picture.
        ledger.next = 0;
        let mut out = Vec::with_capacity(ledger.stretches.len());
        for i in 0..ledger.stretches.len() {
            let first = self
                .trial_prefix_end(&ledger, &ledger.stretches[i])
                .unwrap_or_else(|| ledger.stretches[i].from.saturating_sub(1).max(1));
            let last = (ledger.stretches[i].last_inconclusive + 1).min(frames);
            let read = (first, last);
            ledger.stretches[i].read = Some(read);
            out.push(read);
        }
        self.ledger = Some(ledger);
        out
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
            let mut analyzer = self.fresh_pattern_pass(ledger, stretch)?;
            if !ledger.exact
                && let Some((trial_from, _)) = stretch.trials.first()
                && first > stretch.from
                && let Some((safe_froms, _)) = trial_prefix_start(
                    timeline,
                    &self.patterns,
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
        let needs_area = ledger.waits_for(number - 1);
        let current = ledger.waits_for(number);
        let bits = ledger.presence.get(number as usize).copied().unwrap_or(0);
        let run = ledger.run.as_mut()?;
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
        #[cfg(test)]
        {
            ledger.counts.replayed += 1;
        }
        let mut measures = number >= stretch.from;
        if !ledger.exact
            && let Some((from, _)) = stretch.trials.first()
            && number < *from
        {
            if measures {
                let mut saved = None;
                let bits = ledger.presence.get(number as usize).copied().unwrap_or(0);
                let work = &mut *run.analyzer;
                for (i, stage) in work.patterns.iter_mut().enumerate() {
                    if let Some(d) = &mut stage.detector {
                        let photo = &work.photometries[stage.key.photometry];
                        d.advance_reference(
                            number,
                            match if i < 8 { (bits >> (2 * i)) & 3 } else { 0 } {
                                1 => Ok(false),
                                2 => Ok(true),
                                _ => Err(Arc::clone(
                                    saved.get_or_insert_with(|| Arc::new(frame.clone())),
                                )),
                            },
                            timeline,
                            &work.bands,
                            &mut work.pattern_staging,
                            &photo.photometer,
                        );
                    }
                }
            }
            if number + 1 < *from {
                return Some(());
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
        run.analyzer
            .analyse_patterns(frame, measures.then_some(&mut run.kept))
            .ok()?;
        // A trial must settle strictly before the two turn memories
        // preceding its first request. Stop as soon as that becomes impossible.
        if !ledger.exact
            && !stretch.trials.is_empty()
            && let Some((requested, deadline)) = ledger
                .backlog
                .front()
                .filter(|entry| entry.number <= last)
                .map(|entry| {
                    (
                        entry.number,
                        crate::pattern::PatternDetector::history_due(entry.number, timeline),
                    )
                })
            && (number + 1 == deadline || number == requested)
        {
            let valid = run
                .analyzer
                .patterns
                .iter()
                .filter_map(|s| s.detector.as_ref())
                .all(|d| d.history_settled_before(deadline));
            if !valid {
                ledger.retry = true;
                ledger.run = None;
                return Some(());
            }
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

    /// Prepare the detailed pass at the chosen start with its original photometry.
    fn fresh_pattern_pass(&self, ledger: &Ledger, stretch: &Stretch) -> Option<Self> {
        let timeline = self.timeline.as_ref()?;
        let trial = (!ledger.exact).then(|| stretch.trials.first()).flatten();
        fresh_pattern_pass_for(
            &ledger.rule_sets,
            ledger.viewing_condition,
            self.format,
            timeline,
            stretch,
            trial,
            Arc::clone(&self.bands),
        )
    }

    pub(super) fn allow_retry(&mut self) {
        if let Some(ledger) = &mut self.ledger {
            ledger.exact = false;
        }
    }

    pub(super) fn replay_needs_retry(&self) -> bool {
        self.ledger.as_ref().is_some_and(|ledger| ledger.retry)
    }

    /// What the bound pass asked the detailed pass to measure again, for the tests.
    #[cfg(test)]
    pub(super) fn replay_counts(&self) -> ReplayCounts {
        self.ledger
            .as_ref()
            .map_or(ReplayCounts::default(), |ledger| ledger.counts)
    }

    pub(super) fn retry_stretches(&mut self) -> Vec<(u32, u32)> {
        let frames = self.timeline.as_ref().map_or(0, Timeline::frames);
        let Some(mut ledger) = self.ledger.take() else {
            return vec![];
        };
        if !ledger.retry {
            self.ledger = Some(ledger);
            return vec![];
        }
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
        let out = ledger.stretches[next..]
            .iter()
            .filter_map(|s| s.read)
            .collect();
        self.ledger = Some(ledger);
        out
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
        }
        Some(())
    }

    /// Measures `frame` and, with `kept`, scans it for patterns and keeps the patterns of the
    /// frame before there.
    fn analyse_patterns(
        &mut self,
        frame: &Frame,
        kept: Option<&mut Vec<Replayed>>,
    ) -> Result<(), AnalysisError> {
        let position = self.frames;
        if *frame.format() != self.format {
            return Err(AnalysisError::FormatChanged { frame: position });
        }
        let number = self
            .clock
            .advance(frame.timestamp())
            .map_err(|_| AnalysisError::TimestampNotIncreasing { frame: position })?;
        let keep_from = self.oldest_frame_reached();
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

    /// Number of replay stretches currently pending after Pass 1.
    pub(super) fn pending_replay_stretch_count(&mut self) -> usize {
        self.flush_async_pattern_bounds();
        self.release_window();
        self.ledger.as_ref().map_or(0, |l| l.stretches.len())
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

        self.flush_async_pattern_bounds();
        self.release_window();
        let Some(timeline) = self.timeline.as_ref() else {
            return false;
        };
        let Some(mut ledger) = self.ledger.take() else {
            return false;
        };
        if ledger.stretches.len() <= 1 || workers <= 1 {
            self.ledger = Some(ledger);
            return false;
        }
        ledger.stated = stated;
        ledger.next = 0;
        let frames = timeline.frames();
        let format = self.format;
        let shared_bands = Arc::clone(&self.bands);
        let worker_count = workers.min(ledger.stretches.len());

        // Order stretches longest-first (LPT) across the shared worker pool.
        let stretch_plans: Vec<(usize, u32, u32)> = ledger
            .stretches
            .iter()
            .enumerate()
            .map(|(idx, stretch)| {
                let full_first = stretch.from.saturating_sub(1).max(1);
                let last = (stretch.last_inconclusive + 1).min(frames);
                (idx, full_first, last)
            })
            .collect();
        let mut order: Vec<usize> = (0..stretch_plans.len()).collect();
        order.sort_by_key(|&i| {
            let (_, full_first, last) = stretch_plans[i];
            std::cmp::Reverse(last.saturating_sub(full_first))
        });

        let rule_sets = ledger.rule_sets.as_slice();
        let viewing_condition = ledger.viewing_condition;
        let ledger_stated = ledger.stated;
        let ledger_exact = ledger.exact;
        let stretches = ledger.stretches.as_slice();
        let backlog = &ledger.backlog;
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
        let waits_for = |number: u32| -> bool {
            let Some(front) = backlog.front() else {
                return false;
            };
            number
                .checked_sub(front.number)
                .and_then(|offset| backlog.get(usize::try_from(offset).ok()?))
                .is_some_and(|entry| entry.number == number && entry.bounds.is_none())
        };

        let run_attempt = |reader: &mut R,
                           worker_bands: &Arc<Bands>,
                           stretch: &Stretch,
                           trial: Option<&(u32, Arc<Restart>)>,
                           safe_froms: Option<&[u32]>,
                           first: u32,
                           last: u32,
                           local_presence: &mut BTreeMap<u32, u16>|
         -> Attempt {
            let Some(mut fresh) = fresh_pattern_pass_for(
                rule_sets,
                viewing_condition,
                format,
                timeline,
                stretch,
                trial,
                Arc::clone(worker_bands),
            ) else {
                return Attempt::Done(StretchOutcome {
                    replayed: Vec::new(),
                    measured_end: None,
                    failed: true,
                });
            };
            if trial.is_some()
                && first > stretch.from
                && let Some(sfroms) = safe_froms
            {
                for (i, stage) in fresh.patterns.iter_mut().enumerate() {
                    if let Some(d) = &mut stage.detector {
                        let sfrom = sfroms.get(i).copied().unwrap_or(stretch.from);
                        let photo = &fresh.photometries[stage.key.photometry];
                        for n in sfrom..first {
                            let bits = local_presence
                                .get(&n)
                                .copied()
                                .unwrap_or_else(|| presence.get(n as usize).copied().unwrap_or(0));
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
            let first_entry_due = if trial.is_some() {
                backlog
                    .iter()
                    .find(|entry| {
                        entry.number >= stretch.from
                            && entry.number <= last
                            && entry.bounds.is_none()
                    })
                    .map(|entry| {
                        (
                            entry.number,
                            crate::pattern::PatternDetector::history_due(entry.number, timeline),
                        )
                    })
            } else {
                None
            };
            let trial_from = trial.map(|(f, _)| *f);
            let local_snapshot = local_presence.clone();
            let need_frame = |pos: u64| -> bool {
                let Some(tfrom) = trial_from else {
                    return true;
                };
                let Ok(num) = u32::try_from(pos + 1) else {
                    return true;
                };
                if num + 1 >= tfrom || num < stretch.from || patterns_ref.len() > 8 {
                    return true;
                }
                let bits = local_snapshot
                    .get(&num)
                    .copied()
                    .unwrap_or_else(|| presence.get(num as usize).copied().unwrap_or(0));
                for i in 0..patterns_ref.len() {
                    if active_stage_mask & (3 << (2 * i)) != 0 {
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
            let mut failed = false;
            let first_ts = (first >= 1 && first <= frames).then(|| timeline.timestamp(first));
            read_stretch(
                reader,
                u64::from(first - 1),
                u64::from(last - 1),
                first_ts,
                &need_frame,
                &mut |position, maybe_frame| {
                    let Some(number) = position.checked_add(1).and_then(|n| u32::try_from(n).ok())
                    else {
                        failed = true;
                        return false;
                    };
                    if number != expected || number == 0 || number > frames {
                        failed = true;
                        return false;
                    }
                    let bits = local_presence
                        .get(&number)
                        .copied()
                        .unwrap_or_else(|| presence.get(number as usize).copied().unwrap_or(0));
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
                        expected += 1;
                        if number >= stretch.from {
                            for (i, stage) in fresh.patterns.iter_mut().enumerate() {
                                if let Some(d) = &mut stage.detector {
                                    let code = if i < 8 { (bits >> (2 * i)) & 3 } else { 0 };
                                    if code != 1 && code != 2 {
                                        failed = true;
                                        return false;
                                    }
                                    let photo = &fresh.photometries[stage.key.photometry];
                                    d.advance_reference(
                                        number,
                                        Ok(code == 2),
                                        timeline,
                                        &fresh.bands,
                                        &mut fresh.pattern_staging,
                                        &photo.photometer,
                                    );
                                }
                            }
                        }
                        return true;
                    }
                    let frame = maybe_frame.expect("checked Some above");
                    if frame.timestamp() != timeline.timestamp(number)
                        || frame.format() != &format
                        || !verify(position, &frame)
                    {
                        failed = true;
                        return false;
                    }
                    let needs_area = waits_for(number - 1);
                    let current = waits_for(number);
                    for (i, stage) in fresh.patterns.iter_mut().enumerate() {
                        if let Some(detector) = stage.detector.as_mut() {
                            detector.history_only = !current;
                            detector.known_empty_map =
                                !current && i < 8 && ((bits >> (2 * i)) & 3) == 1;
                        }
                    }
                    expected += 1;
                    let mut measures = number >= stretch.from;
                    if let Some(tfrom) = trial_from
                        && number < tfrom
                    {
                        if measures {
                            let mut saved = None;
                            for (i, stage) in fresh.patterns.iter_mut().enumerate() {
                                if let Some(d) = &mut stage.detector {
                                    let photo = &fresh.photometries[stage.key.photometry];
                                    let code = if i < 8 { (bits >> (2 * i)) & 3 } else { 0 };
                                    let mut noted: Vec<(u32, bool)> = Vec::new();
                                    d.advance_reference_noting(
                                        number,
                                        match code {
                                            1 => Ok(false),
                                            2 => Ok(true),
                                            _ => {
                                                Err(Arc::clone(saved.get_or_insert_with(|| {
                                                    Arc::new(frame.clone())
                                                })))
                                            }
                                        },
                                        timeline,
                                        &fresh.bands,
                                        &mut fresh.pattern_staging,
                                        &photo.photometer,
                                        &mut |k, found| noted.push((k, found)),
                                    );
                                    if i < 8 {
                                        for (k, found) in noted {
                                            let base = local_presence
                                                .get(&k)
                                                .copied()
                                                .unwrap_or_else(|| {
                                                    presence.get(k as usize).copied().unwrap_or(0)
                                                });
                                            let updated = (base & !(3 << (2 * i)))
                                                | ((1 + u16::from(found)) << (2 * i));
                                            local_presence.insert(k, updated);
                                        }
                                    }
                                }
                            }
                        }
                        if number + 1 < tfrom {
                            return true;
                        }
                        measures = false;
                    }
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
                    if number == last && number == frames {
                        if fresh.end_patterns(ledger_stated, &mut kept).is_err() {
                            failed = true;
                            return false;
                        }
                        measured_end = fresh.timeline.as_ref().map(Timeline::end_of_newest);
                    }
                    for item in std::mem::take(&mut kept) {
                        if let Some(measured) = item.number()
                            && waits_for(measured)
                        {
                            replayed.push((measured, item));
                        }
                    }
                    true
                },
            );
            if needs_retry {
                return Attempt::Retry;
            }
            if expected != last + 1 {
                failed = true;
            }
            Attempt::Done(StretchOutcome {
                replayed,
                measured_end,
                failed,
            })
        };

        let queue = Mutex::new(VecDeque::from(order));
        let outcomes = Mutex::new(Vec::with_capacity(stretch_plans.len()));
        thread::scope(|scope| {
            for _ in 0..worker_count {
                let queue = &queue;
                let outcomes = &outcomes;
                let stretch_plans = &stretch_plans;
                let run_attempt = &run_attempt;
                let worker_bands = Arc::clone(&shared_bands);
                scope.spawn(move || {
                    let mut reader = make_reader();
                    loop {
                        let next_idx = queue
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .pop_front();
                        let Some(plan_idx) = next_idx else {
                            break;
                        };
                        let (stretch_idx, full_first, last) = stretch_plans[plan_idx];
                        let stretch = &stretches[stretch_idx];
                        let mut local_presence = BTreeMap::new();
                        let mut settled_outcome = None;
                        let full_len = last - full_first + 1;
                        if !ledger_exact {
                            for (ti, trial) in stretch.trials.iter().enumerate() {
                                let prefix = trial_prefix_start(
                                    timeline,
                                    patterns_ref,
                                    presence,
                                    Some(&local_presence),
                                    stretch.from,
                                    trial.0,
                                );
                                // On long stretches whose short trial cannot skip its prefix,
                                // jump directly to the wider trial to avoid decoding twice.
                                if ti == 0
                                    && prefix.is_none()
                                    && full_len >= 900
                                    && stretch.trials.len() > 1
                                {
                                    continue;
                                }
                                let (safe_froms, tf) = match prefix {
                                    Some((sf, start)) => (Some(sf), start),
                                    None => (None, full_first),
                                };
                                if let Attempt::Done(done) = run_attempt(
                                    &mut reader,
                                    &worker_bands,
                                    stretch,
                                    Some(trial),
                                    safe_froms.as_deref(),
                                    tf,
                                    last,
                                    &mut local_presence,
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
                                stretch,
                                None,
                                None,
                                full_first,
                                last,
                                &mut local_presence,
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
                    }
                });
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
        self.ledger = Some(ledger);
        self.drain_ledger();
        true
    }

    /// Whether every held-back result reached the rule sets. Drops what the replay kept.
    pub(super) fn settle_replay(&mut self, end: Option<Timestamp>) -> Result<bool, AnalysisError> {
        self.flush_async_pattern_bounds();
        if let Some(measured) = self.ledger.as_ref().and_then(|ledger| ledger.measured_end) {
            self.end_last_frame(end)?;
            if self.timeline.as_ref().map(Timeline::end_of_newest) != Some(measured) {
                return Ok(false);
            }
        }
        if let Some(ledger) = self.ledger.as_mut() {
            ledger.release_previous(false);
        }
        self.drain_ledger();
        Ok(self
            .ledger
            .take()
            .is_none_or(|ledger| !ledger.failed && ledger.backlog.is_empty()))
    }
}
