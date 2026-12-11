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
use crate::pattern::{Dropped, MOTION_LOOKBACK, MOTION_WINDOW, OwnedMeasured, Timeline};
use crate::rule_set::RuleSet;
use crate::viewing_condition::ViewingCondition;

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

/// One frame from the first inconclusive one on.
#[derive(Debug)]
struct Entry {
    number: u32,
    reported: bool,
    /// The bound results, or `None` while the frame waits for its detailed patterns.
    bounds: Option<Vec<(Dropped, u64)>>,
}

/// Frames a detailed pattern pass measures again.
#[derive(Debug)]
struct Stretch {
    /// The first frame measured, which is frame 1 or a restart frame.
    from: u32,
    /// What the pass takes over, when it starts after frame 1.
    restart: Option<Arc<Restart>>,
    last_inconclusive: u32,
    /// The frames read again, from 1 and inclusive: the one before `from` too, for the
    /// luminance it is compared with.
    read: Option<(u32, u32)>,
}

#[derive(Debug)]
struct Run {
    analyzer: Box<Analyzer>,
    kept: Vec<Replayed>,
}

/// The bound results held back and what is needed to measure the inconclusive frames.
#[derive(Debug)]
pub(super) struct Ledger {
    rule_sets: Vec<RuleSet>,
    viewing_condition: ViewingCondition,
    backlog: VecDeque<Entry>,
    replayed: BTreeMap<u32, Replayed>,
    stretches: Vec<Stretch>,
    /// The stretch being read again.
    next: usize,
    run: Option<Run>,
    /// The newest restart frame and what a pass from it takes over.
    restart: Option<(u32, Arc<Restart>)>,
    /// The first frame of the newest unbroken run of frames without a pattern pixel.
    empty_from: Option<u32>,
    /// What a pass from the frame after the newest one applied takes over.
    previous: Option<Arc<Restart>>,
    /// When the last frame stops being shown, where the file states it.
    stated: Option<Timestamp>,
    failed: bool,
}

impl Ledger {
    /// Gives back `bounds` to apply now, or holds them back behind an earlier frame that waits.
    pub(super) fn hold(
        &mut self,
        number: u32,
        reported: bool,
        bounds: Option<Vec<(Dropped, u64)>>,
    ) -> Option<Vec<(Dropped, u64)>> {
        if bounds.is_some() && self.backlog.is_empty() {
            return bounds;
        }
        if bounds.is_none() {
            self.note_inconclusive(number);
        }
        self.backlog.push_back(Entry {
            number,
            reported,
            bounds,
        });
        None
    }

    fn note_inconclusive(&mut self, number: u32) {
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
        self.stretches.push(Stretch {
            from,
            restart,
            last_inconclusive: number,
            read: None,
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
            backlog: VecDeque::new(),
            replayed: BTreeMap::new(),
            stretches: Vec::new(),
            next: 0,
            run: None,
            restart: None,
            empty_from: None,
            previous: None,
            stated: None,
            failed: false,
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
    /// keeps. No active detector's luminance can reach its critical difference, so the frame
    /// clears every map and the plateau's runs and claims, and the frame is not a repeat that
    /// reuses a map or a held observation. Every frame back to one older than the motion
    /// window, the memory of turns and each detector's time on screen had an empty map, so
    /// no presence, motion, stillness or turn reaches back past the frames the fresh detector
    /// sees. `after` is what a pass from the next frame takes over.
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
        let empty = certified
            && active
                .clone()
                .all(|(_, detector, _)| detector.bound_map_empty(number));
        if empty {
            let from = *ledger.empty_from.get_or_insert(number);
            let clears = active.clone().all(|(stage, _, snap)| {
                !snap.repeated
                    && !stage
                        .key
                        .critical_difference
                        .has_possible_edge(snap.range.0, snap.range.1)
            });
            let settled = [MOTION_WINDOW, MOTION_LOOKBACK]
                .into_iter()
                .chain(active.map(|(stage, _, _)| stage.key.time_on_screen))
                .all(|span| from < timeline.oldest_within(number, span));
            if clears
                && settled
                && let Some(before) = ledger.previous.take()
            {
                ledger.restart = Some((number, before));
            }
        } else {
            ledger.empty_from = None;
        }
        ledger.previous = after;
    }

    /// The stretches of frames to read again, from 1 and inclusive. `stated` is when the
    /// last frame stops being shown, where the file states it.
    pub(super) fn replay_stretches(&mut self, stated: Option<Timestamp>) -> Vec<(u32, u32)> {
        self.flush_async_pattern_bounds();
        let frames = self.timeline.as_ref().map_or(0, Timeline::frames);
        let Some(ledger) = self.ledger.as_deref_mut() else {
            return Vec::new();
        };
        ledger.stated = stated;
        ledger
            .stretches
            .iter_mut()
            .map(|stretch| {
                let read = (
                    stretch.from.saturating_sub(1).max(1),
                    (stretch.last_inconclusive + 1).min(frames),
                );
                stretch.read = Some(read);
                read
            })
            .collect()
    }

    /// Takes frame `number` again, for a stretch of [`Self::replay_stretches`].
    pub(super) fn replay(&mut self, number: u32, frame: &Frame) {
        let Some(mut ledger) = self.ledger.take() else {
            return;
        };
        if !ledger.failed && self.replay_into(&mut ledger, number, frame).is_none() {
            ledger.failed = true;
            ledger.run = None;
        }
        self.ledger = Some(ledger);
        self.drain_ledger();
    }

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
            let analyzer = self.fresh_pattern_pass(ledger, stretch)?;
            ledger.run = Some(Run {
                analyzer: Box::new(analyzer),
                kept: Vec::new(),
            });
        }
        let run = ledger.run.as_mut()?;
        let measures = number >= stretch.from;
        run.analyzer
            .analyse_patterns(frame, measures.then_some(&mut run.kept))
            .ok()?;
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
            ledger.run = None;
            ledger.next += 1;
        }
        Some(())
    }

    /// A detailed pattern pass that starts at `stretch.from` as one from the first frame
    /// would be there.
    fn fresh_pattern_pass(&self, ledger: &Ledger, stretch: &Stretch) -> Option<Self> {
        let mut fresh = Self::new(&ledger.rule_sets, ledger.viewing_condition, self.format).ok()?;
        fresh.bands = Arc::clone(&self.bands);
        if let Some(restart) = &stretch.restart {
            fresh.take_over(restart)?;
        }
        let timeline = self.timeline.as_ref()?;
        fresh.timeline = Some(timeline.first(stretch.from - 1));
        Some(fresh)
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
        self.measure(frame, number, keep_from);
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
    fn drain_ledger(&mut self) {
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
        self.drain_ledger();
        self.ledger
            .take()
            .is_none_or(|ledger| !ledger.failed && ledger.backlog.is_empty())
    }
}
