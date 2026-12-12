//! The analysis: frames in, one verdict per rule set out.
//!
//! An [`Analyzer`] takes the frames of one video in order and checks every
//! selected rule set in the same pass. Rule sets whose limits are equal share
//! the work: photometry runs once per photometric model, transition detection
//! once per critical difference or chromaticity distance, and counting once
//! per kind of flash, transition limit, ring size, merge rule and admission
//! rule. The area test, a relaxed tier, scene changes, the failures and the
//! warnings are kept per rule set.
//! `docs/adr/0054-one-pass-core-with-rule-sets-as-data.md` in the repository
//! says why.
//!
//! A verdict covers luminance flashes, red flashes, scene changes where a
//! rule set limits them and, for the rule sets whose text has a pattern
//! rule, regular patterns. The pattern check shares the photometry stages
//! and runs one pattern detector per photometric model, critical difference
//! and pattern parameters, see `docs/architecture/pattern-model.md`.

// Every number here is compared with a limit of a standard.
#![deny(clippy::float_arithmetic)]

use std::sync::Arc;

use crate::bands::Bands;
use crate::flash::admission::{FrameSize, Scratch};
use crate::flash::balance::Boxes;
use crate::flash::clock::{Clock, ClockError, Edge, FIRST_FRAME_NUMBER, FrameNumber};
use crate::frame::{Frame, FrameFormat, Timestamp};
use crate::pattern::{
    Band, DetectorKey, GreyCodes, PatternDetector, PlateauMode, SharedPeer, Staging, Timeline,
};
use crate::rule_set::Interval;
use crate::time_range::{Limits, Margins, Place, TimeRange};
use crate::viewing_condition::ViewingCondition;

mod counting;
mod finish;
mod join;
mod parallel;
pub use parallel::ParallelAnalyzer;
mod pattern_async;
mod red_cohorts;
mod replay;
mod result;
mod rule_state;
mod setup;
mod spans;
mod stages;
mod tier;

use counting::CountingStage;
use pattern_async::{
    AsyncPatternBounds, BoundStageSnapshot, PreScanJob, PreScanOut, StagePreScanPlan,
};
use rule_state::{RuleState, frame_pixels};
use setup::Lengths;
use spans::Gate;
use stages::{
    CodeValueHistory, CriticalStandIn, DetectionStage, PhotometryStage, RedDetectionStage,
};

pub use crate::flash::balance::BalancedTransitions;
pub use crate::flash::counting::Bounds;
pub use crate::viewing_condition::Window;
pub use result::{
    Analysis, AnalysisError, CountKind, CountStretch, Failure, FrameTime, LenientOutcome, Limit,
    RuleSetResult, Stages, Verdict, Warning, WarningKind, not_checked,
};

/// The bound of each pattern stage as `(dropped, young, on_screen)`, or `None` when detailed history is
/// required, and the evicted luminance planes, each with its photometry stage.
type PatternBounds = (
    Option<Vec<(crate::pattern::Dropped, u64, u64)>>,
    Vec<(usize, Arc<Vec<u32>>)>,
);

/// One pattern detector slot: either active or standing in behind another whose
/// critical difference agrees on every luminance pair seen so far.
#[derive(Debug)]
struct PatternStage {
    key: DetectorKey,
    pairs: Vec<u8>,
    band: Band,
    width: usize,
    pixels: usize,
    stand_in: Option<CriticalStandIn>,
    /// Earlier stage whose critical difference agrees below `cutoff`, retained
    /// after detachment so agreeing frames still share per-frame work.
    peer: Option<CriticalStandIn>,
    /// Whether this detached stage's `stillness` still matches `peer`'s (true
    /// until some single frame can disagree within-frame).
    synced_with_peer: bool,
    /// Whether this detached stage's `plateau` still matches `peer`'s (stays
    /// true even across bright frames until a bright-state plateau run appears).
    plateau_synced_with_peer: bool,
    detector: Option<PatternDetector>,
}

impl PatternStage {
    fn ask_for(&mut self, pairs: u8) {
        if !self.pairs.contains(&pairs) {
            self.pairs.push(pairs);
            self.pairs.sort_unstable();
        }
    }

    fn can_stand_in_for(&self, other: &Self) -> Option<u32> {
        (self.stand_in.is_none()
            && self.key.photometry == other.key.photometry
            && self.key.least_pairs == other.key.least_pairs
            && self.key.checkerboards_exempt == other.key.checkerboards_exempt
            && self.key.time_on_screen == other.key.time_on_screen)
            .then(|| {
                self.key
                    .critical_difference
                    .disagreement_cutoff(other.key.critical_difference)
            })
            .flatten()
    }

    fn activate(&mut self, grey: GreyCodes) {
        let mut detector = PatternDetector::new(self.key, self.band, self.width, self.pixels, grey);
        for &pairs in &self.pairs {
            detector.ask_for(pairs);
        }
        self.detector = Some(detector);
    }

    fn band(&self) -> &Band {
        &self.band
    }
}

/// Checks the frames of one video against the selected rule sets.
#[derive(Debug)]
pub struct Analyzer {
    pass: MeasurementPass,
    unresolved: bool,
    offered_end: Option<Timestamp>,
    format: FrameFormat,
    frame: FrameSize,
    viewing_condition: ViewingCondition,
    clock: Clock,
    frames: u64,
    /// The R'G'B' code values of the newest frames. A red transition reads
    /// the chromaticity of a pixel from them, and only for a pixel whose
    /// saturated-red flag changed, see
    /// `docs/adr/0067-red-detection-keeps-code-values-and-measures-chromaticity-on-demand.md`.
    code_values: CodeValueHistory,
    /// Whether the newest frame has the exact same R'G'B' code values as the
    /// frame immediately before it.
    same_code_values_as_before: bool,
    /// Whether any frame seen so far contained a non-grey pixel (`r != g || g != b`).
    ever_non_grey: bool,
    photometries: Vec<PhotometryStage>,
    detections: Vec<DetectionStage>,
    red_detections: Vec<RedDetectionStage>,
    red_cohorts: Vec<red_cohorts::Cohorts>,
    countings: Vec<CountingStage>,
    rules: Vec<RuleState>,
    /// The bands that conversion, photometry, detection and counting split
    /// the frame into, and the threads that work on them.
    bands: Arc<Bands>,
    /// The boxes in which the transitions of a flash area are held against
    /// each other.
    boxes: Boxes,
    scratch: Scratch,
    /// The timestamps of every frame, when a rule set checks patterns.
    timeline: Option<Timeline>,
    patterns: Vec<PatternStage>,
    /// The time range the analysis is limited to, when it is.
    limits: Option<Limits>,
    /// The frames whose findings are reported.
    gate: Gate,
    /// The staging plane the pattern detectors share.
    pattern_staging: Staging,
    /// Per-stage scratch buffers allocated on demand during detailed replay so independent
    /// pattern stages run concurrently on the shared thread pool.
    replay_staging: Vec<Staging>,
    /// Optional frame-parallel worker pool for pattern-bound pre-scans.
    async_pattern: Option<AsyncPatternBounds>,
    /// The lengths of the lists of states and stages before the states that
    /// measure HDR content with the numbers for SDR content, while there are
    /// such states.
    before_sdr_numbers: Option<Lengths>,
    /// The end of the margin after the time range, once a frame after it
    /// ended the analysis: the newest frame lasts until then, as in a video
    /// that holds only the frames read
    /// (`docs/adr/0214-the-last-frame-lasts-as-long-as-the-file-says.md`).
    margin_end: Option<Timestamp>,
    /// The pattern bound results held back behind inconclusive frames, when a detailed pass
    /// over stretches of the video can settle them.
    ledger: Option<Box<replay::Ledger>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
/// The stages included in this measurement.
enum MeasurementPass {
    #[default]
    /// Measure flashes and patterns in full detail.
    Both,
    /// Measure flashes and prove the pattern limits from their shared photometry.
    FlashAndBounds,
}

impl MeasurementPass {
    const fn uses_bounds(self) -> bool {
        matches!(self, Self::FlashAndBounds)
    }
}

/// What [`Analyzer::offer`] did with a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offered {
    /// The frame lies before the time range and its margin: it was counted,
    /// not analysed.
    Skipped,
    /// The frame was analysed.
    Analysed,
    /// The frame lies after the time range and its margin. It was not
    /// analysed, and no later frame will be: the caller can stop decoding.
    Ended,
}

impl Analyzer {
    /// The first pictures of open and recently closed flash spans.
    fn flash_starts(&self) -> impl Iterator<Item = FrameTime> + '_ {
        self.rules.iter().flat_map(|rule| {
            rule.kinds
                .iter()
                .flat_map(|kind| kind.spans.recent_starts())
                .chain(
                    rule.scene
                        .iter()
                        .flat_map(|scene| scene.spans.recent_starts()),
                )
                .chain(rule.tier.iter().flat_map(tier::TierState::recent_starts))
        })
    }

    /// Whether every frame evaluated by the bounds pass is fully decided.
    fn pattern_bounds_resolved(&self) -> bool {
        !self.unresolved
    }

    fn check_pattern_bounds(&mut self, timestamp: Timestamp) {
        let timeline = self
            .timeline
            .get_or_insert_with(|| Timeline::new(timestamp.time_base));
        timeline.push(timestamp.pts);
        let number = timeline.frames();
        if self.unresolved {
            return;
        }
        self.part_from_pattern_stand_ins();
        let snapshots = self.pattern_bound_snapshots();
        let limits = self.pattern_area_limits();
        let pixels = frame_pixels(self.frame);
        let offered_end = self
            .offered_end
            .filter(|t| t.time_base == timestamp.time_base && t.pts > timestamp.pts)
            .map(|t| i128::from(t.pts));
        let timeline = self
            .timeline
            .as_ref()
            .expect("the newest timestamp was pushed");
        let (result, recycled) = run_pattern_bounds(
            &mut self.patterns,
            &mut self.pattern_staging,
            number,
            timeline,
            offered_end,
            &snapshots,
            &limits,
            pixels,
            &self.bands,
        );
        drop(snapshots);
        for (photometry, plane) in recycled {
            self.photometries[photometry].luminance.recycle(plane);
        }
        self.apply_pattern_bounds(number, timestamp, pixels, result);
    }

    /// Enables asynchronous frame-parallel pattern-bound pre-scans up to `workers` concurrent tasks.
    pub(super) fn enable_async_pattern_bounds(&mut self, workers: usize) {
        if self.patterns.is_empty() {
            return;
        }
        self.async_pattern = Some(AsyncPatternBounds::new(
            workers,
            self.frame.width,
            Arc::clone(&self.bands),
        ));
    }

    /// Waits for all in-flight asynchronous pattern-bound pre-scans and applies them in order.
    pub(super) fn flush_async_pattern_bounds(&mut self) {
        self.drain_async_pattern_bounds(true);
    }

    /// Drains ready asynchronous pattern-bound results (`blocking == false`), or blocks until all
    /// submitted frames have been applied in strict frame order (`blocking == true`).
    fn drain_async_pattern_bounds(&mut self, blocking: bool) {
        loop {
            let next = {
                let Some(pool) = self.async_pattern.as_mut() else {
                    return;
                };
                if blocking {
                    pool.take_next_blocking()
                } else {
                    pool.try_take_ready()
                }
            };
            let Some(done) = next else {
                return;
            };
            self.apply_prescanned_pattern_frame(done);
        }
    }

    fn needs_pattern_stand_in_change(&self) -> bool {
        for stage in &self.patterns {
            if let Some(stand_in) = stage.stand_in {
                let stage_critical = stage.key.critical_difference;
                let stand_in_critical = self.patterns[stand_in.index].key.critical_difference;
                let photometry = &self.photometries[stage.key.photometry];
                if stand_in_critical.can_disagree_within(
                    stage_critical,
                    photometry.min_at_or_above(stand_in.cutoff),
                    photometry.video_max_luminance,
                ) {
                    return true;
                }
            }
            if stage.synced_with_peer
                && let Some(peer) = stage.peer
            {
                let stage_critical = stage.key.critical_difference;
                let peer_critical = self.patterns[peer.index].key.critical_difference;
                let photometry = &self.photometries[stage.key.photometry];
                if peer_critical.can_disagree_within(
                    stage_critical,
                    photometry.frame_min_at_or_above(peer.cutoff),
                    photometry.frame_max_luminance,
                ) {
                    return true;
                }
            }
        }
        false
    }

    fn build_prescan_plans(&self, snapshots: &[BoundStageSnapshot]) -> Vec<StagePreScanPlan> {
        let mut handled = vec![false; self.patterns.len()];
        let mut plans = Vec::with_capacity(self.patterns.len());
        for index in 0..self.patterns.len() {
            if handled[index] {
                continue;
            }
            let snap = &snapshots[index];
            let stage = &self.patterns[index];
            if stage.detector.is_none() || snap.repeated || snap.peer_index.is_some() {
                handled[index] = true;
                continue;
            }
            let paired_follower = ((index + 1)..self.patterns.len()).find(|&other| {
                !handled[other]
                    && self.patterns[other].detector.is_some()
                    && self.patterns[other]
                        .peer
                        .is_some_and(|peer| peer.index == index)
                    && snapshots[other].peer_index.is_none()
                    && !snapshots[other].repeated
                    && snapshots[other].photometry == snap.photometry
                    && self.patterns[other].key.least_pairs == stage.key.least_pairs
            });
            if let Some(follower) = paired_follower {
                let cutoff = self.patterns[follower]
                    .peer
                    .expect("paired follower has a peer")
                    .cutoff;
                plans.push(StagePreScanPlan::Pair {
                    first_idx: index,
                    second_idx: follower,
                    cutoff,
                    crit_a: stage.key.critical_difference,
                    crit_b: self.patterns[follower].key.critical_difference,
                    band: stage.band,
                    least_pairs: stage.key.least_pairs,
                    checkerboards_exempt_a: stage.key.checkerboards_exempt,
                    checkerboards_exempt_b: self.patterns[follower].key.checkerboards_exempt,
                });
                handled[index] = true;
                handled[follower] = true;
            } else {
                plans.push(StagePreScanPlan::Single {
                    stage_idx: index,
                    critical: stage.key.critical_difference,
                    band: stage.band,
                    least_pairs: stage.key.least_pairs,
                    checkerboards_exempt: stage.key.checkerboards_exempt,
                });
                handled[index] = true;
            }
        }
        plans
    }

    fn apply_prescanned_pattern_frame(&mut self, done: PreScanOut) {
        let PreScanOut {
            number,
            timestamp,
            offered_end,
            snapshots,
            prescanned,
            cancelled,
            restart,
        } = done;
        if cancelled || self.unresolved {
            for snap in snapshots {
                self.photometries[snap.photometry]
                    .luminance
                    .recycle(snap.luminance);
            }
            return;
        }
        let limits = self.pattern_area_limits();
        let pixels = frame_pixels(self.frame);
        let timeline = self
            .timeline
            .as_ref()
            .expect("timeline holds every submitted frame");
        let can_probe = self
            .ledger
            .as_ref()
            .is_some_and(|ledger| ledger.worth_probing(number))
            && self
                .rules
                .iter()
                .filter_map(|r| r.rule_set.pattern)
                .all(|p| {
                    p.changing_pairs == 6 && !p.stationary_area.is_exceeded(pixels * 2 / 5, pixels)
                });
        let (result, recycled) = apply_prescanned_bounds(
            can_probe,
            &mut self.patterns,
            &mut self.pattern_staging,
            number,
            timeline,
            offered_end,
            &snapshots,
            prescanned,
            &limits,
            pixels,
            &self.bands,
        );
        self.note_restart(number, &snapshots, result.is_some(), restart);
        for snap in snapshots {
            self.photometries[snap.photometry]
                .luminance
                .recycle(snap.luminance);
        }
        for (photometry, plane) in recycled {
            self.photometries[photometry].luminance.recycle(plane);
        }
        self.apply_pattern_bounds(number, timestamp, pixels, result);
        if let (Some(pool), Some(ledger)) = (&self.async_pattern, &self.ledger) {
            pool.detailed(ledger.detailed_run());
        }
        if self.unresolved
            && let Some(pool) = &self.async_pattern
        {
            pool.cancel();
        }
    }

    /// Runs Flash detection/admission/counting concurrently with `check_pattern_bounds`
    /// on the shared thread pool, or via the asynchronous frame-parallel pattern workers
    /// when configured, then applies both results in deterministic order.
    #[expect(
        clippy::too_many_lines,
        reason = "takes the pattern stages, runs the flash steps beside the pattern bounds, inline or on the asynchronous workers, and applies both in frame order; the two paths share the taken stages and the timeline"
    )]
    fn analyse_flash_and_bounds(&mut self, number: FrameNumber, at: FrameTime, need_detect: bool) {
        let timestamp = at.timestamp;
        let timeline = self
            .timeline
            .get_or_insert_with(|| Timeline::new(timestamp.time_base));
        timeline.push(timestamp.pts);
        let pattern_number = timeline.frames();
        if self.unresolved {
            if let Some(pool) = &self.async_pattern {
                pool.cancel();
            }
            if need_detect {
                self.detect_transitions(number);
            }
            self.track_scene_changes(number, at);
            self.admit_and_count(number, at);
            return;
        }
        if self.async_pattern.is_some() {
            if self.needs_pattern_stand_in_change() {
                self.flush_async_pattern_bounds();
                if self.unresolved {
                    if need_detect {
                        self.detect_transitions(number);
                    }
                    self.track_scene_changes(number, at);
                    self.admit_and_count(number, at);
                    return;
                }
                self.part_from_pattern_stand_ins();
            }
            // Enforce bounded in-flight memory before submitting another frame.
            while self
                .async_pattern
                .as_ref()
                .is_some_and(AsyncPatternBounds::is_full)
            {
                let next = self
                    .async_pattern
                    .as_mut()
                    .and_then(AsyncPatternBounds::take_next_blocking);
                let Some(done) = next else {
                    break;
                };
                self.apply_prescanned_pattern_frame(done);
                if self.unresolved {
                    if need_detect {
                        self.detect_transitions(number);
                    }
                    self.track_scene_changes(number, at);
                    self.admit_and_count(number, at);
                    return;
                }
            }
            let snapshots = self.pattern_bound_snapshots();
            let plans = self.build_prescan_plans(&snapshots);
            let limits: Arc<[crate::rule_set::AreaLimit]> = self.pattern_area_limits().into();
            let pixels = frame_pixels(self.frame);
            let offered_end = self
                .offered_end
                .filter(|t| t.time_base == timestamp.time_base && t.pts > timestamp.pts)
                .map(|t| i128::from(t.pts));
            let restart = self.restart_after_newest();
            if let Some(pool) = self.async_pattern.as_mut() {
                pool.submit(PreScanJob {
                    number: pattern_number,
                    timestamp,
                    offered_end,
                    snapshots,
                    plans,
                    limits,
                    pixels,
                    restart,
                });
            }
            if need_detect {
                self.detect_transitions(number);
            }
            self.track_scene_changes(number, at);
            self.admit_and_count(number, at);
            self.drain_async_pattern_bounds(false);
            return;
        }
        self.part_from_pattern_stand_ins();
        let snapshots = self.pattern_bound_snapshots();
        let limits = self.pattern_area_limits();
        let pixels = frame_pixels(self.frame);
        let offered_end = self
            .offered_end
            .filter(|t| t.time_base == timestamp.time_base && t.pts > timestamp.pts)
            .map(|t| i128::from(t.pts));
        let mut patterns = core::mem::take(&mut self.patterns);
        let mut pattern_staging = core::mem::take(&mut self.pattern_staging);
        let timeline = self
            .timeline
            .take()
            .expect("the newest timestamp was pushed");
        let bands = Arc::clone(&self.bands);
        let ((), (result, recycled)) = bands.join(
            || {
                if need_detect {
                    self.detect_transitions(number);
                }
                self.track_scene_changes(number, at);
                self.admit_and_count(number, at);
            },
            || {
                run_pattern_bounds(
                    &mut patterns,
                    &mut pattern_staging,
                    pattern_number,
                    &timeline,
                    offered_end,
                    &snapshots,
                    &limits,
                    pixels,
                    &bands,
                )
            },
        );
        self.patterns = patterns;
        self.pattern_staging = pattern_staging;
        self.timeline = Some(timeline);
        drop(snapshots);
        for (photometry, plane) in recycled {
            self.photometries[photometry].luminance.recycle(plane);
        }
        self.apply_pattern_bounds(pattern_number, timestamp, pixels, result);
    }

    fn pattern_area_limits(&self) -> Vec<crate::rule_set::AreaLimit> {
        self.rules
            .iter()
            .filter_map(|r| r.rule_set.pattern)
            .flat_map(|p| [p.stationary_area, p.changing_area])
            .collect()
    }

    fn pattern_bound_snapshots(&self) -> Vec<BoundStageSnapshot> {
        self.patterns
            .iter()
            .map(|stage| {
                let photo = &self.photometries[stage.key.photometry];
                let peer_agrees = stage.peer.is_some_and(|peer| {
                    let peer_stage = &self.patterns[peer.index];
                    !peer_stage.key.critical_difference.can_disagree_within(
                        stage.key.critical_difference,
                        photo.frame_min_at_or_above(peer.cutoff),
                        photo.frame_max_luminance,
                    )
                });
                BoundStageSnapshot {
                    photometry: stage.key.photometry,
                    luminance: photo
                        .luminance
                        .now_arc()
                        .expect("current frame luminance exists"),
                    block_ranges: Arc::clone(&photo.block_ranges),
                    range: (photo.frame_min_luminance, photo.frame_max_luminance),
                    repeated: photo.same_luminance_as_before,
                    peer_index: peer_agrees
                        .then(|| stage.peer.expect("peer_agrees implies peer").index),
                }
            })
            .collect()
    }

    fn apply_pattern_bounds(
        &mut self,
        number: u32,
        timestamp: Timestamp,
        pixels: u64,
        result: Option<Vec<(crate::pattern::Dropped, u64, u64)>>,
    ) {
        let reported = self.gate.reports(FrameTime {
            frame: self.gate.position(number),
            timestamp,
        });
        if let Some(ledger) = self.ledger.as_deref_mut() {
            ledger.hold(number, reported, result);
            self.drain_ledger();
        } else if let Some(bounds) = result {
            track_bounds(&mut self.rules, number, reported, pixels, &bounds);
        } else {
            self.unresolved = true;
        }
    }

    /// Chooses which stages this worker measures.
    fn measure_part(&mut self, pass: MeasurementPass) {
        self.pass = pass;
    }

    /// Drops the states that measure HDR content with the numbers for SDR
    /// content, and the stages only they read, once some pixel went above
    /// the level of each of them: no such state can give a result any more.
    fn drop_the_sdr_numbers_once_exceeded(&mut self) {
        let Some(before) = self.before_sdr_numbers else {
            return;
        };
        let photometries = &self.photometries;
        if !self.rules[before.rules..]
            .iter()
            .all(|rule| rule.ruled_out(photometries))
        {
            return;
        }
        self.flush_async_pattern_bounds();
        self.rules.truncate(before.rules);
        self.detections.truncate(before.detections);
        self.red_detections.truncate(before.red_detections);
        self.red_cohorts.truncate(before.red_cohorts);
        self.countings.truncate(before.countings);
        self.patterns.truncate(before.patterns);
        self.before_sdr_numbers = None;
    }

    /// Takes the next frame of the video.
    ///
    /// The stages run in the order of the analysis model: photometry,
    /// transition detection, scene changes, admission, counting, flash area,
    /// a relaxed tier, failures. De-interlacing, a spatial filter and motion
    /// compensation would come before photometry. They are open points of
    /// the analysis model and do nothing: a frame is measured as it was
    /// decoded.
    ///
    /// # Errors
    ///
    /// [`AnalysisError::FormatChanged`] when the frame's format is not the
    /// one the analysis was started with. [`AnalysisError::TimeBaseChanged`]
    /// and [`AnalysisError::TimestampNotIncreasing`] when the timestamp does
    /// not continue the frames before. [`AnalysisError::TooManyFrames`] when
    /// the video has more frames than the analysis can number. A refused
    /// frame changes nothing.
    pub fn push(&mut self, frame: &Frame) -> Result<(), AnalysisError> {
        if self.limits.is_some() {
            // Without the next frame's time no frame can be skipped.
            return self.offer(frame, None).map(|_| ());
        }
        self.analyse(frame)
    }

    /// Limits what the analysis reports to the frames of `range`, and what it
    /// reads to the range and `margins` around it. Every frame of the video
    /// then goes through [`Analyzer::offer`], from the first one on: the
    /// first frame is time 0, and the frames before the margin are counted
    /// so that positions stay positions in the video.
    ///
    /// A failure or a warning that goes on across an edge of the range is
    /// reported for the frames inside the range only, with its measured
    /// values taken over those frames. The result is exactly that of a video
    /// holding only the frames read, from the start of the margin before
    /// the range to the end of the margin after it. With the margins of
    /// [`Margins::for_rule_sets`] a flash failure is the one the whole video
    /// has on the same frames, because no count looks back further than the
    /// margin before. A warning or a pattern result at an edge of the range
    /// can differ from the whole video's, see
    /// `docs/adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md`.
    ///
    /// # Errors
    ///
    /// [`AnalysisError::TimeRangeAfterTheFirstFrame`] when a frame was given
    /// already.
    pub fn limit_to(&mut self, range: TimeRange, margins: Margins) -> Result<(), AnalysisError> {
        if self.frames > 0 || self.gate.skipped > 0 {
            return Err(AnalysisError::TimeRangeAfterTheFirstFrame);
        }
        self.limits = Some(Limits::new(range, margins));
        self.gate.limited = true;
        Ok(())
    }

    /// Takes the next frame of the video, followed by a frame shown at `next`,
    /// or by none when it is the last frame. Without a time range every frame
    /// is analysed, as by [`Analyzer::push`].
    ///
    /// # Errors
    ///
    /// The errors of [`Analyzer::push`], also for a frame that is skipped:
    /// a frame whose time base differs from the first frame's or whose
    /// timestamp is not after the frame before it.
    pub fn offer(
        &mut self,
        frame: &Frame,
        next: Option<Timestamp>,
    ) -> Result<Offered, AnalysisError> {
        if self.pass.uses_bounds()
            && self
                .offered_end
                .is_some_and(|expected| expected != frame.timestamp())
        {
            self.unresolved = true;
            if let Some(pool) = &self.async_pattern {
                pool.cancel();
            }
        }
        self.offered_end = next;
        let Some(limits) = &mut self.limits else {
            self.analyse(frame)?;
            return Ok(Offered::Analysed);
        };
        let position = self.gate.skipped + self.frames;
        let timestamp = frame.timestamp();
        let time = limits.time_of(timestamp, position)?;
        let next_time = next
            .map(|next| limits.time_of(next, position + 1))
            .transpose()?;
        match limits.place(time, next_time) {
            Place::Before => {
                if self.frames > 0 {
                    // Frames are skipped only before the first analysed one.
                    return Err(AnalysisError::TimestampNotIncreasing { frame: position });
                }
                if next_time.is_some_and(|next| next <= time) {
                    return Err(AnalysisError::TimestampNotIncreasing {
                        frame: position + 1,
                    });
                }
                self.gate.skipped += 1;
                Ok(Offered::Skipped)
            }
            Place::After => {
                self.margin_end = limits.end_of_margin();
                Ok(Offered::Ended)
            }
            Place::Analysed { reported } => {
                let at = FrameTime {
                    frame: position,
                    timestamp,
                };
                if reported {
                    self.gate.first.get_or_insert(at);
                } else if self.gate.first.is_some() && self.gate.last.is_none() {
                    self.gate.last = Some(position - 1);
                }
                self.analyse(frame)?;
                Ok(Offered::Analysed)
            }
        }
    }

    /// Analyses the next frame.
    fn analyse(&mut self, frame: &Frame) -> Result<(), AnalysisError> {
        let position = self.gate.skipped + self.frames;
        if *frame.format() != self.format {
            return Err(AnalysisError::FormatChanged { frame: position });
        }
        let number = self
            .clock
            .advance(frame.timestamp())
            .map_err(|error| match error {
                ClockError::TimeBaseChanged => AnalysisError::TimeBaseChanged { frame: position },
                ClockError::NotIncreasing => {
                    AnalysisError::TimestampNotIncreasing { frame: position }
                }
                ClockError::TooManyFrames => AnalysisError::TooManyFrames,
            })?;

        let keep_from = self.oldest_frame_reached();
        let fused_detected = self.measure_and_detect_fused(frame, number, keep_from);
        if !fused_detected {
            self.measure(frame, number, keep_from);
        }
        self.drop_the_sdr_numbers_once_exceeded();
        if self.pass == MeasurementPass::FlashAndBounds && !self.patterns.is_empty() {
            let at = FrameTime {
                frame: position,
                timestamp: frame.timestamp(),
            };
            self.analyse_flash_and_bounds(number, at, !fused_detected);
            self.frames += 1;
            return Ok(());
        }
        if !fused_detected {
            self.detect_transitions(number);
        }
        let at = FrameTime {
            frame: position,
            timestamp: frame.timestamp(),
        };
        self.track_scene_changes(number, at);
        // Detection and counting work on bands of rows. Admission runs between them on the
        // whole frame, so a step that needs sums over the whole frame belongs there. The
        // photometry history still holds the frame before, which every lookback reaches.
        self.admit_and_count(number, at);
        if self.pass == MeasurementPass::FlashAndBounds {
            self.check_pattern_bounds(frame.timestamp());
        } else {
            self.check_patterns(frame.timestamp());
        }
        self.frames += 1;
        Ok(())
    }

    /// The oldest frame the newest frame is compared with by any detection
    /// stage. The frames before it are no longer needed.
    fn oldest_frame_reached(&self) -> FrameNumber {
        let lookbacks = self.detections.iter().map(|stage| stage.lookback);
        let red_lookbacks = self.red_detections.iter().map(|stage| stage.lookback);
        lookbacks
            .chain(red_lookbacks)
            .map(|lookback| oldest_frame_compared(&self.clock, lookback))
            .min()
            .unwrap_or(FrameNumber::MAX)
    }

    /// Measures the patterns of the frame before, which ends where the frame
    /// at `timestamp` starts, then scans the newest frame for patterns.
    fn check_patterns(&mut self, timestamp: Timestamp) {
        self.check_patterns_keeping(timestamp, None, None);
    }

    /// [`Self::check_patterns`], keeping the patterns measured in `kept` when given.
    #[expect(
        clippy::too_many_lines,
        reason = "the direct and replay passes advance the same pattern stages in frame order"
    )]
    fn check_patterns_keeping(
        &mut self,
        timestamp: Timestamp,
        kept: Option<&mut Vec<replay::Replayed>>,
        known_empty: Option<&[bool]>,
    ) {
        if self.patterns.is_empty() {
            return;
        }
        let timeline = self
            .timeline
            .get_or_insert_with(|| Timeline::new(timestamp.time_base));
        timeline.push(timestamp.pts);
        let number = timeline.frames();
        for stage in &mut self.patterns {
            let Some(detector) = stage.detector.as_mut() else {
                continue;
            };
            let photometry = &self.photometries[stage.key.photometry];
            if photometry.same_luminance_as_before
                && photometry.frame_min_luminance < photometry.frame_max_luminance
            {
                detector.repeat(number, photometry.luminance.now());
            }
        }
        let frame_pixels = frame_pixels(self.frame);
        measure_patterns(
            &mut self.patterns,
            &mut self.rules,
            timeline,
            i128::from(timestamp.pts),
            frame_pixels,
            self.gate,
            &self.bands,
            kept,
        );
        self.part_from_pattern_stand_ins_for_detailed();
        let timeline = self
            .timeline
            .as_ref()
            .expect("the timeline was created above");
        let stage_count = self.patterns.len();
        let mut depends_on_peer = vec![false; stage_count];
        let mut plateau_follower_of: Vec<Option<usize>> = vec![None; stage_count];
        for index in 0..stage_count {
            if self.patterns[index].detector.is_none() {
                continue;
            }
            if let Some(peer) = self.patterns[index].peer {
                let photometry = &self.photometries[self.patterns[index].key.photometry];
                let peer_stage = &self.patterns[peer.index];
                let within_frame_disagrees =
                    peer_stage.key.critical_difference.can_disagree_within(
                        self.patterns[index].key.critical_difference,
                        photometry.frame_min_at_or_above(peer.cutoff),
                        photometry.frame_max_luminance,
                    );
                if !within_frame_disagrees {
                    depends_on_peer[index] = true;
                } else if self.patterns[index].plateau_synced_with_peer {
                    if plateau_follower_of[peer.index].is_none() {
                        plateau_follower_of[peer.index] = Some(index);
                    } else {
                        let (before, after) = self.patterns.split_at_mut(index);
                        let peer_det = before[peer.index]
                            .detector
                            .as_ref()
                            .expect("a peer pattern detector is active");
                        after[0]
                            .detector
                            .as_mut()
                            .expect("a detached pattern detector is active")
                            .sync_plateau_from(peer_det);
                        after[0].plateau_synced_with_peer = false;
                    }
                }
            }
        }
        let plateau_modes: Vec<PlateauMode> = (0..stage_count)
            .map(|i| {
                if let Some(f_idx) = plateau_follower_of[i] {
                    PlateauMode::OwnCheckingPeer(self.patterns[f_idx].key.critical_difference)
                } else if !depends_on_peer[i] && self.patterns[i].plateau_synced_with_peer {
                    PlateauMode::SkipSynced
                } else {
                    PlateauMode::Own
                }
            })
            .collect();
        let mut plateau_disagreed = vec![false; stage_count];
        let mut fused_follower_of: Vec<Option<(usize, u32)>> = vec![None; stage_count];
        let mut is_fused_follower = vec![false; stage_count];
        for index in 0..stage_count {
            if self.patterns[index].detector.is_none() || depends_on_peer[index] {
                continue;
            }
            if let Some(peer) = self.patterns[index].peer
                && self.patterns[peer.index].detector.is_some()
                && !depends_on_peer[peer.index]
                && fused_follower_of[peer.index].is_none()
            {
                fused_follower_of[peer.index] = Some((index, peer.cutoff));
                is_fused_follower[index] = true;
            }
        }
        let has_fused = is_fused_follower.iter().any(|&f| f);
        let independent_count = self
            .patterns
            .iter()
            .enumerate()
            .filter(|(i, s)| s.detector.is_some() && !depends_on_peer[*i])
            .count();
        if (independent_count > 1 || has_fused) && !self.bands.is_single_threaded() {
            self.replay_staging
                .resize_with(stage_count, Staging::default);
            let mut stage_slots: Vec<Option<PatternStage>> =
                self.patterns.drain(..).map(Some).collect();
            let mut staging_slots: Vec<Option<Staging>> =
                self.replay_staging.drain(..).map(Some).collect();
            enum ScanJob {
                Single(usize, PatternStage, Staging, bool),
                Paired(
                    usize,
                    PatternStage,
                    Staging,
                    usize,
                    PatternStage,
                    Staging,
                    u32,
                    bool,
                ),
            }
            let mut jobs = Vec::new();
            for index in 0..stage_count {
                if depends_on_peer[index]
                    || is_fused_follower[index]
                    || stage_slots[index]
                        .as_ref()
                        .is_none_or(|s| s.detector.is_none())
                {
                    continue;
                }
                if let Some((f_idx, cutoff)) = fused_follower_of[index] {
                    jobs.push(ScanJob::Paired(
                        index,
                        stage_slots[index].take().expect("primary stage"),
                        staging_slots[index].take().expect("primary staging"),
                        f_idx,
                        stage_slots[f_idx].take().expect("follower stage"),
                        staging_slots[f_idx].take().expect("follower staging"),
                        cutoff,
                        false,
                    ));
                } else {
                    jobs.push(ScanJob::Single(
                        index,
                        stage_slots[index].take().expect("single stage"),
                        staging_slots[index].take().expect("single staging"),
                        false,
                    ));
                }
            }
            let photometries = &self.photometries;
            let bands = &self.bands;
            let done = bands.run(jobs, |mut job| {
                match &mut job {
                    ScanJob::Single(index, stage, staging, pd) => {
                        let detector = stage
                            .detector
                            .as_mut()
                            .expect("independent stage is active");
                        let photometry = &photometries[stage.key.photometry];
                        let block_ranges = (!photometry.block_ranges.is_empty())
                            .then_some(photometry.block_ranges.as_slice());
                        *pd = detector.scan_with_peer(
                            number,
                            photometry.luminance.now(),
                            photometry.same_luminance_as_before,
                            (
                                photometry.frame_min_luminance,
                                photometry.frame_max_luminance,
                            ),
                            block_ranges,
                            photometry.grey_now.as_ref(),
                            timeline,
                            bands,
                            staging,
                            None,
                            plateau_modes[*index],
                            known_empty
                                .and_then(|flags| flags.get(*index))
                                .copied()
                                .unwrap_or(false),
                        );
                        if !stage.plateau_synced_with_peer {
                            detector.check_trial(
                                number,
                                photometry.same_luminance_as_before,
                                timeline,
                                None,
                            );
                        }
                    }
                    ScanJob::Paired(
                        p_idx,
                        primary,
                        p_staging,
                        f_idx,
                        follower,
                        f_staging,
                        cutoff,
                        pd,
                    ) => {
                        let det_a = primary.detector.as_mut().expect("primary stage is active");
                        let det_b = follower
                            .detector
                            .as_mut()
                            .expect("follower stage is active");
                        let photometry = &photometries[primary.key.photometry];
                        let block_ranges = (!photometry.block_ranges.is_empty())
                            .then_some(photometry.block_ranges.as_slice());
                        *pd = PatternDetector::scan_pair(
                            det_a,
                            det_b,
                            *cutoff,
                            number,
                            photometry.luminance.now(),
                            photometry.same_luminance_as_before,
                            (
                                photometry.frame_min_luminance,
                                photometry.frame_max_luminance,
                            ),
                            block_ranges,
                            photometry.grey_now.as_ref(),
                            timeline,
                            bands,
                            p_staging,
                            f_staging,
                            plateau_modes[*p_idx],
                            plateau_modes[*f_idx],
                            known_empty
                                .and_then(|flags| flags.get(*p_idx))
                                .copied()
                                .unwrap_or(false),
                            known_empty
                                .and_then(|flags| flags.get(*f_idx))
                                .copied()
                                .unwrap_or(false),
                        );
                        if !primary.plateau_synced_with_peer {
                            det_a.check_trial(
                                number,
                                photometry.same_luminance_as_before,
                                timeline,
                                None,
                            );
                        }
                        if !follower.plateau_synced_with_peer {
                            det_b.check_trial(
                                number,
                                photometry.same_luminance_as_before,
                                timeline,
                                None,
                            );
                        }
                    }
                }
                job
            });
            for job in done {
                match job {
                    ScanJob::Single(index, stage, staging, pd) => {
                        plateau_disagreed[index] = pd;
                        stage_slots[index] = Some(stage);
                        staging_slots[index] = Some(staging);
                    }
                    ScanJob::Paired(
                        p_idx,
                        primary,
                        p_staging,
                        f_idx,
                        follower,
                        f_staging,
                        _,
                        pd,
                    ) => {
                        plateau_disagreed[p_idx] = pd;
                        stage_slots[p_idx] = Some(primary);
                        staging_slots[p_idx] = Some(p_staging);
                        stage_slots[f_idx] = Some(follower);
                        staging_slots[f_idx] = Some(f_staging);
                    }
                }
            }
            self.patterns = stage_slots.into_iter().map(Option::unwrap).collect();
            self.replay_staging = staging_slots.into_iter().map(Option::unwrap).collect();
        } else {
            for index in 0..stage_count {
                if depends_on_peer[index] {
                    continue;
                }
                let photometry_index = self.patterns[index].key.photometry;
                let plateau_synced = self.patterns[index].plateau_synced_with_peer;
                let Some(detector) = self.patterns[index].detector.as_mut() else {
                    continue;
                };
                let photometry = &self.photometries[photometry_index];
                let block_ranges = (!photometry.block_ranges.is_empty())
                    .then_some(photometry.block_ranges.as_slice());
                plateau_disagreed[index] = detector.scan_with_peer(
                    number,
                    photometry.luminance.now(),
                    photometry.same_luminance_as_before,
                    (
                        photometry.frame_min_luminance,
                        photometry.frame_max_luminance,
                    ),
                    block_ranges,
                    photometry.grey_now.as_ref(),
                    timeline,
                    &self.bands,
                    &mut self.pattern_staging,
                    None,
                    plateau_modes[index],
                    known_empty
                        .and_then(|flags| flags.get(index))
                        .copied()
                        .unwrap_or(false),
                );
                if !plateau_synced {
                    detector.check_trial(
                        number,
                        photometry.same_luminance_as_before,
                        timeline,
                        None,
                    );
                }
            }
        }
        for index in 0..stage_count {
            if !depends_on_peer[index] && self.patterns[index].plateau_synced_with_peer {
                let (before, after) = self.patterns.split_at_mut(index);
                let stage = &mut after[0];
                let Some(detector) = stage.detector.as_mut() else {
                    continue;
                };
                let peer = stage.peer.expect("plateau-synced stage has a peer");
                let peer_det = before[peer.index]
                    .detector
                    .as_ref()
                    .expect("a peer pattern detector is active");
                let photometry = &self.photometries[stage.key.photometry];
                if plateau_disagreed[peer.index] {
                    let block_ranges = (!photometry.block_ranges.is_empty())
                        .then_some(photometry.block_ranges.as_slice());
                    detector.reset_and_observe_plateau(
                        number,
                        photometry.luminance.now(),
                        photometry.same_luminance_as_before,
                        (
                            photometry.frame_min_luminance,
                            photometry.frame_max_luminance,
                        ),
                        block_ranges,
                        timeline,
                        &self.bands,
                    );
                    stage.plateau_synced_with_peer = false;
                }
                detector.check_trial(
                    number,
                    photometry.same_luminance_as_before,
                    timeline,
                    stage.plateau_synced_with_peer.then_some(peer_det),
                );
                continue;
            }
            if !depends_on_peer[index] {
                continue;
            }
            let (before, after) = self.patterns.split_at_mut(index);
            let stage = &mut after[0];
            let Some(detector) = stage.detector.as_mut() else {
                continue;
            };
            let photometry = &self.photometries[stage.key.photometry];
            let peer = stage.peer.expect("dependent stage has a peer");
            let peer_det = before[peer.index]
                .detector
                .as_ref()
                .expect("a peer pattern detector is active");
            let block_ranges =
                (!photometry.block_ranges.is_empty()).then_some(photometry.block_ranges.as_slice());
            let shared = Some(SharedPeer {
                detector: peer_det,
                synced_state: stage.synced_with_peer,
            });
            let p_mode = if stage.plateau_synced_with_peer {
                PlateauMode::SkipSynced
            } else {
                PlateauMode::Own
            };
            let _ = detector.scan_with_peer(
                number,
                photometry.luminance.now(),
                photometry.same_luminance_as_before,
                (
                    photometry.frame_min_luminance,
                    photometry.frame_max_luminance,
                ),
                block_ranges,
                photometry.grey_now.as_ref(),
                timeline,
                &self.bands,
                &mut self.pattern_staging,
                shared,
                p_mode,
                known_empty
                    .and_then(|flags| flags.get(index))
                    .copied()
                    .unwrap_or(false),
            );
            detector.check_trial(
                number,
                photometry.same_luminance_as_before,
                timeline,
                stage.plateau_synced_with_peer.then_some(peer_det),
            );
        }
    }

    /// Detailed-mode counterpart to [`Self::part_from_pattern_stand_ins`]: detaches
    /// stand-ins when cross-frame luminances can disagree, breaks `stillness` sharing
    /// on bright frames, and keeps `plateau_synced_with_peer` intact whenever the peer
    /// has no active plateau runs or claims so exact per-frame checking decides whether
    /// `plateau` actually diverges.
    fn part_from_pattern_stand_ins_for_detailed(&mut self) {
        for index in 0..self.patterns.len() {
            if let Some(stand_in) = self.patterns[index].stand_in {
                let stage_critical = self.patterns[index].key.critical_difference;
                let stand_in_critical = self.patterns[stand_in.index].key.critical_difference;
                let photometry = &self.photometries[self.patterns[index].key.photometry];
                if !stand_in_critical.can_disagree_within(
                    stage_critical,
                    photometry.min_at_or_above(stand_in.cutoff),
                    photometry.video_max_luminance,
                ) {
                    continue;
                }
                let mut cloned = self.patterns[stand_in.index]
                    .detector
                    .as_ref()
                    .expect("a stand-in pattern detector is active")
                    .clone();
                cloned.key = self.patterns[index].key;
                self.patterns[index].detector = Some(cloned);
                self.patterns[index].stand_in = None;
                self.patterns[index].synced_with_peer = true;
                self.patterns[index].plateau_synced_with_peer = true;
            }
            if (self.patterns[index].synced_with_peer
                || self.patterns[index].plateau_synced_with_peer)
                && let Some(peer) = self.patterns[index].peer
            {
                let stage_critical = self.patterns[index].key.critical_difference;
                let peer_critical = self.patterns[peer.index].key.critical_difference;
                let photometry = &self.photometries[self.patterns[index].key.photometry];
                if peer_critical.can_disagree_within(
                    stage_critical,
                    photometry.frame_min_at_or_above(peer.cutoff),
                    photometry.frame_max_luminance,
                ) {
                    let (before, after) = self.patterns.split_at_mut(index);
                    let peer_det = before[peer.index]
                        .detector
                        .as_ref()
                        .expect("a peer pattern detector is active");
                    let det = after[0]
                        .detector
                        .as_mut()
                        .expect("a detached pattern detector is active");
                    if after[0].synced_with_peer {
                        det.sync_stillness_from(peer_det);
                        after[0].synced_with_peer = false;
                    }
                    if after[0].plateau_synced_with_peer && peer_det.has_plateau_runs_or_claims() {
                        det.sync_plateau_from(peer_det);
                        after[0].plateau_synced_with_peer = false;
                    }
                }
            }
        }
    }

    /// Detaches any pattern stage whose stand-in can now disagree with it on
    /// the luminances seen up through the newest frame, and breaks `stillness`/
    /// `plateau` sharing once a single frame can disagree within-frame.
    fn part_from_pattern_stand_ins(&mut self) {
        for index in 0..self.patterns.len() {
            if let Some(stand_in) = self.patterns[index].stand_in {
                let stage_critical = self.patterns[index].key.critical_difference;
                let stand_in_critical = self.patterns[stand_in.index].key.critical_difference;
                let photometry = &self.photometries[self.patterns[index].key.photometry];
                if !stand_in_critical.can_disagree_within(
                    stage_critical,
                    photometry.min_at_or_above(stand_in.cutoff),
                    photometry.video_max_luminance,
                ) {
                    continue;
                }
                let mut cloned = self.patterns[stand_in.index]
                    .detector
                    .as_ref()
                    .expect("a stand-in pattern detector is active")
                    .clone();
                cloned.key = self.patterns[index].key;
                self.patterns[index].detector = Some(cloned);
                self.patterns[index].stand_in = None;
                self.patterns[index].synced_with_peer = true;
                self.patterns[index].plateau_synced_with_peer = true;
            }
            if self.patterns[index].synced_with_peer
                && let Some(peer) = self.patterns[index].peer
            {
                let stage_critical = self.patterns[index].key.critical_difference;
                let peer_critical = self.patterns[peer.index].key.critical_difference;
                let photometry = &self.photometries[self.patterns[index].key.photometry];
                if peer_critical.can_disagree_within(
                    stage_critical,
                    photometry.frame_min_at_or_above(peer.cutoff),
                    photometry.frame_max_luminance,
                ) {
                    let (before, after) = self.patterns.split_at_mut(index);
                    let peer_det = before[peer.index]
                        .detector
                        .as_ref()
                        .expect("a peer pattern detector is active");
                    after[0]
                        .detector
                        .as_mut()
                        .expect("a detached pattern detector is active")
                        .sync_stillness_and_plateau_from(peer_det);
                    after[0].synced_with_peer = false;
                    after[0].plateau_synced_with_peer = false;
                }
            }
        }
    }
}

/// Applies pre-scanned spatial pattern-bound results for frame `number` in strict frame order.
#[expect(
    clippy::too_many_arguments,
    reason = "pattern stages, shared staging, timeline, snapshots, prescanned bounds, limits and pool"
)]
fn apply_prescanned_bounds(
    can_probe: bool,
    patterns: &mut [PatternStage],
    staging: &mut Staging,
    number: u32,
    timeline: &Timeline,
    offered_end: Option<i128>,
    snapshots: &[BoundStageSnapshot],
    mut prescanned: Vec<Option<crate::pattern::PreScanned>>,
    limits: &[crate::rule_set::AreaLimit],
    pixels: u64,
    bands: &Bands,
) -> PatternBounds {
    let exceeds = |count| limits.iter().any(|area| area.is_exceeded(count, pixels));
    let mut bounds: Vec<Option<(crate::pattern::Dropped, u64, u64)>> = vec![None; patterns.len()];
    let mut recycled_all = Vec::new();
    let mut recycled_stage = Vec::new();
    for index in 0..patterns.len() {
        let snap = &snapshots[index];
        let (before, after) = patterns.split_at_mut(index);
        let stage = &mut after[0];
        let result = if let Some(detector) = stage.detector.as_mut() {
            recycled_stage.clear();
            detector.begin_probe(
                number,
                &snap.luminance,
                can_probe && !snap.repeated,
                &mut recycled_stage,
            );
            let areas = if let Some(ps) = prescanned[index].take() {
                detector.apply_prescanned_bound(
                    number,
                    timeline,
                    offered_end,
                    &snap.luminance,
                    &snap.block_ranges,
                    ps,
                    bands,
                    staging,
                    &mut recycled_stage,
                    &exceeds,
                )
            } else {
                let peer = snap.peer_index.map(|peer_idx| {
                    before[peer_idx]
                        .detector
                        .as_ref()
                        .expect("an agreeing peer pattern detector is active")
                });
                detector.check_bound(
                    number,
                    timeline,
                    offered_end,
                    &snap.luminance,
                    &snap.block_ranges,
                    snap.range,
                    snap.repeated,
                    peer,
                    bands,
                    staging,
                    &mut recycled_stage,
                    &exceeds,
                )
            };
            for plane in recycled_stage.drain(..) {
                recycled_all.push((snap.photometry, plane));
            }
            areas.map(|(d, y)| (d, y, detector.certified_mature(number)))
        } else {
            bounds[stage
                .stand_in
                .expect("an inactive detector has a stand-in")
                .index]
        };
        bounds[index] = result;
    }
    (bounds.into_iter().collect(), recycled_all)
}

/// Evaluates all pattern bounds for frame `number`, returning either per-stage
/// `(dropped, young)` results or `None` when detailed history is required, plus
/// evicted luminance planes to return to photometry reuse pools.
#[expect(
    clippy::too_many_arguments,
    reason = "pattern stages, shared staging, timeline, snapshots, limits and thread pool"
)]
#[expect(
    clippy::too_many_lines,
    reason = "one pass over the pattern stages in order, where a stage reuses a peer, fuses its scan with a follower or scans alone; the cases share the split stage borrows and the recycled planes"
)]
fn run_pattern_bounds(
    patterns: &mut [PatternStage],
    staging: &mut Staging,
    number: u32,
    timeline: &Timeline,
    offered_end: Option<i128>,
    snapshots: &[BoundStageSnapshot],
    limits: &[crate::rule_set::AreaLimit],
    pixels: u64,
    bands: &Bands,
) -> PatternBounds {
    let exceeds = |count| limits.iter().any(|area| area.is_exceeded(count, pixels));
    let mut bounds: Vec<Option<(crate::pattern::Dropped, u64)>> = vec![None; patterns.len()];
    let mut evaluated = vec![false; patterns.len()];
    let mut recycled_all = Vec::new();
    let mut recycled_stage = Vec::new();
    for index in 0..patterns.len() {
        if evaluated[index] {
            continue;
        }
        evaluated[index] = true;
        let snap = &snapshots[index];
        // When a bright frame prevents whole-frame peer reuse for a following detector on the
        // same luminance plane (e.g. ITU-R BT.1702-3 + NHK/JBA on BT.1886), fuse both scans
        // so non-row gathers and agreeing lines run once.
        let paired_follower = if patterns[index].detector.is_some() && !snap.repeated {
            let least_a = patterns[index].key.least_pairs;
            ((index + 1)..patterns.len()).find(|&other| {
                !evaluated[other]
                    && patterns[other].detector.is_some()
                    && patterns[other].peer.is_some_and(|peer| peer.index == index)
                    && snapshots[other].peer_index.is_none()
                    && !snapshots[other].repeated
                    && snapshots[other].photometry == snap.photometry
                    && patterns[other].key.least_pairs == least_a
            })
        } else {
            None
        };
        if let Some(follower) = paired_follower {
            let cutoff = patterns[follower]
                .peer
                .expect("paired follower has a peer")
                .cutoff;
            let (left, right) = patterns.split_at_mut(follower);
            let first = left[index]
                .detector
                .as_mut()
                .expect("first paired detector is active");
            let second = right[0]
                .detector
                .as_mut()
                .expect("second paired detector is active");
            recycled_stage.clear();
            let areas = crate::pattern::PatternDetector::check_bound_pair(
                first,
                second,
                cutoff,
                number,
                timeline,
                offered_end,
                &snap.luminance,
                &snap.block_ranges,
                snap.range,
                bands,
                staging,
                &mut recycled_stage,
                &exceeds,
            );
            for plane in recycled_stage.drain(..) {
                recycled_all.push((snap.photometry, plane));
            }
            let (res_a, res_b) = areas.map_or((None, None), |(a, b)| (Some(a), Some(b)));
            bounds[index] = res_a;
            bounds[follower] = res_b;
            evaluated[follower] = true;
            continue;
        }
        let (before, after) = patterns.split_at_mut(index);
        let stage = &mut after[0];
        let result = if let Some(detector) = stage.detector.as_mut() {
            let peer = snap.peer_index.map(|peer_idx| {
                before[peer_idx]
                    .detector
                    .as_ref()
                    .expect("an agreeing peer pattern detector is active")
            });
            recycled_stage.clear();
            let areas = detector.check_bound(
                number,
                timeline,
                offered_end,
                &snap.luminance,
                &snap.block_ranges,
                snap.range,
                snap.repeated,
                peer,
                bands,
                staging,
                &mut recycled_stage,
                &exceeds,
            );
            for plane in recycled_stage.drain(..) {
                recycled_all.push((snap.photometry, plane));
            }
            areas
        } else {
            bounds[stage
                .stand_in
                .expect("an inactive detector has a stand-in")
                .index]
        };
        bounds[index] = result;
    }
    (
        bounds
            .into_iter()
            .map(|b| b.map(|(d, y)| (d, y, 0)))
            .collect(),
        recycled_all,
    )
}

/// Hands the bound results of frame `number` to the rule sets that read patterns.
fn track_bounds(
    rules: &mut [RuleState],
    number: u32,
    reported: bool,
    pixels: u64,
    bounds: &[(crate::pattern::Dropped, u64, u64)],
) {
    for rule in rules {
        if let Some(state) = &mut rule.pattern {
            let (dropped, young, mature) = bounds[state.detector];
            state.track_below_limits(number, dropped, young, mature, pixels, reported);
        }
    }
}

/// The index of the pattern stage currently serving `index`.
fn pattern_for(stages: &[PatternStage], index: usize) -> usize {
    stages[index]
        .stand_in
        .map_or(index, |stand_in| stand_in.index)
}

/// Measures the patterns of the frame each detector scanned last, which
/// ended at `end` in ticks of the timeline, and hands them to the rule sets
/// that read the detector, with whether `gate` reports the frame. The
/// pixels are measured on the threads of `bands`. With `kept`, the
/// patterns go there instead, for rule sets of another analysis.
#[expect(
    clippy::too_many_arguments,
    reason = "detectors, their readers, the frame's end and size, the gate, threads and the replay's list"
)]
fn measure_patterns(
    detectors: &mut [PatternStage],
    rules: &mut [RuleState],
    timeline: &Timeline,
    end: i128,
    frame_pixels: u64,
    gate: Gate,
    bands: &Bands,
    kept: Option<&mut Vec<replay::Replayed>>,
) {
    let mapping: Vec<usize> = (0..detectors.len())
        .map(|index| pattern_for(detectors, index))
        .collect();
    let mut replayed = kept
        .is_some()
        .then(|| replay::Replayed::new(mapping.clone()));
    for index in 0..detectors.len() {
        let (before, after) = detectors.split_at_mut(index);
        let stage = &mut after[0];
        let Some(detector) = stage.detector.as_mut() else {
            continue;
        };
        let shared_claims = (stage.synced_with_peer || stage.plateau_synced_with_peer).then(|| {
            let peer = stage.peer.expect("synced stage has a peer");
            before[peer.index]
                .detector
                .as_ref()
                .expect("a peer pattern detector is active")
                .plateau_claims()
        });
        let Some(measured) = detector.measure_with_claims(end, timeline, bands, shared_claims)
        else {
            continue;
        };
        if let Some(replayed) = &mut replayed {
            replayed.keep(index, measured.to_owned());
            continue;
        }
        let reported = gate.reports(FrameTime {
            frame: gate.position(measured.number),
            timestamp: timeline.timestamp(measured.number),
        });
        for state in rules.iter_mut().filter_map(|rule| rule.pattern.as_mut()) {
            if mapping[state.detector] == index {
                state.track(&measured, frame_pixels, reported);
            }
        }
    }
    if let (Some(kept), Some(replayed)) = (kept, replayed)
        && !replayed.is_empty()
    {
        kept.push(replayed);
    }
}

/// The oldest frame the newest frame is compared with under `lookback`: the
/// frame before the oldest frame at most `lookback` old.
///
/// A screen shows a frame until the next one replaces it. So the frame
/// before the oldest one inside the lookback was on screen when the lookback
/// began, and a change away from it first shows inside the lookback. Reading
/// it makes the lookback run from the first frame that shows a change, which
/// is how the source of the 66 ms measures them. Without it a change over two
/// frames would count at 60 frames per second and not at 30, and a video
/// below 15 frames per second would have no transition at all, see
/// `docs/adr/0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md`.
/// The first frames of a video have no frame before the oldest one, and
/// are compared from the first frame.
fn oldest_frame_compared(clock: &Clock, lookback: Interval) -> FrameNumber {
    clock
        .oldest_within(lookback, Edge::Inside)
        .saturating_sub(1)
        .max(FIRST_FRAME_NUMBER)
}

#[cfg(test)]
mod tests {
    use super::Analyzer;
    use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
    use crate::frame::{BitDepth, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp};
    use crate::rule_set::{ITU_R_BT1702_3, NHK_JBA_2020, RuleSet};
    use crate::viewing_condition::ViewingCondition;

    fn run_sequence(
        rule_sets: &[RuleSet],
        frames: &[Vec<u16>],
        width: u32,
        height: u32,
    ) -> Vec<super::RuleSetResult> {
        let format = FrameFormat {
            width,
            height,
            bit_depth: BitDepth::new(8).expect("8 bits"),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::Srgb,
                matrix: Matrix::Identity,
                range: Range::Full,
            },
            field_order: FieldOrder::Progressive,
        };
        let time_base = TimeBase::new(1, 30).expect("30 fps");
        let mut analyzer =
            Analyzer::new(rule_sets, ViewingCondition::Default, format).expect("analyzer");
        for (i, samples) in frames.iter().enumerate() {
            let pts = i64::try_from(i).expect("pts");
            let frame = Frame::new(
                format,
                Timestamp { pts, time_base },
                Pixels::PackedRgb(samples.clone()),
            )
            .expect("frame");
            analyzer.push(&frame).expect("push");
        }
        analyzer.finish().expect("finish").results
    }

    fn stripe_frame(width: usize, height: usize, dark: u16, light: u16, shift: usize) -> Vec<u16> {
        let mut out = Vec::with_capacity(width * height * 3);
        for y in 0..height {
            for x in 0..width {
                let v = if ((x + shift) / 4).is_multiple_of(2) {
                    light
                } else {
                    dark
                };
                out.extend_from_slice(&[v, v, v]);
            }
            let _ = y;
        }
        out
    }

    #[test]
    fn detached_nhk_pattern_sharing_matches_independent_analyzers() {
        // 160 cd/m2 in sRGB (white = 200 cd/m2) is ~231 in 8-bit.
        // 232 (~162 cd/m2) vs 255 (200 cd/m2) differs by ~38 cd/m2 with darker >= 160 cd/m2,
        // which NHK/JBA counts and ITU-R BT.1702-3 does not.
        let (width, height) = (128, 64);

        // Scenario 1: cross-frame pulse above 160 cd/m2 (detaches stand_in, keeps synced_with_peer
        // because no single frame has both >= 160 and >= +20 above it — dark stripes at 0, light
        // stripes pulsing between 232 and 255).
        let mut cross_frame = Vec::new();
        for f in 0..24 {
            let light = if (f / 2) % 2 == 0 { 232 } else { 255 };
            cross_frame.push(stripe_frame(width, height, 0, light, 0));
        }

        // Scenario 2: bright within-frame stripes (232 vs 255 -> within-frame disagreement, breaks
        // synced_with_peer), followed by dark stripes (0 vs 200 -> within-frame agreement, shares
        // scan_map while keeping independent stillness/plateau/motion), then bright again.
        let mut mixed = Vec::new();
        for f in 0..10 {
            mixed.push(stripe_frame(width, height, 232, 255, f % 2));
        }
        for f in 0..12 {
            mixed.push(stripe_frame(width, height, 0, 200, f % 2));
        }
        for f in 0..10 {
            mixed.push(stripe_frame(width, height, 232, 255, 0));
            let _ = f;
        }

        for frames in [&cross_frame, &mixed] {
            let w = u32::try_from(width).expect("width fits in u32");
            let h = u32::try_from(height).expect("height fits in u32");
            let combined = run_sequence(&[ITU_R_BT1702_3, NHK_JBA_2020], frames, w, h);
            let itu_alone = run_sequence(&[ITU_R_BT1702_3], frames, w, h);
            let nhk_alone = run_sequence(&[NHK_JBA_2020], frames, w, h);
            assert_eq!(combined[0], itu_alone[0], "ITU-R mismatch");
            assert_eq!(combined[1], nhk_alone[0], "NHK/JBA mismatch");
        }
    }
}
