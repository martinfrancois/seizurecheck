//! The state of one rule set: the failures and warnings it has found so far, the steps it
//! takes for each frame a counting stage has counted, and the scene changes it tracks.

use crate::bands::Bands;
use crate::flash::admission::FrameSize;
use crate::flash::balance::BalancedTransitions;
use crate::flash::clock::{Clock, Edge, FrameNumber};
use crate::flash::concurrent::SmallBursts;
use crate::flash::counting::tally::{CountFound, PixelsPerCount};
use crate::flash::counting::{BatchOverSnap, Bounds, FlashArea, PACING_FRAMES, RunReadings};
use crate::flash::extended::{BoundsNeeded, ExtendedFlashingState, Near};
use crate::flash::in_view::LargeInView;
use crate::flash::moving::MovingFlashState;
use crate::flash::moving_count::{Finder, Moment, MovingFlashes, Part};
use crate::flash::scene::{SceneChanges, StrongTurns};
use crate::pattern::PatternRuleState;
use crate::photometry::{PhotometricModel, RedTest};
use crate::rule_set::{
    AreaTest, COUNTING_WINDOW, ExtendedFlashing, FlashKind, Interval, LenientReading, Numbers,
    Readings, RuleSet, RuleSetId, SceneChangeRule,
};
use crate::viewing_condition::Window;

use super::Analyzer;
use super::counting::{Counted, CountedFrame, largest_in_frame};
use super::marking::Marking;
use super::result::{
    CountKind, CountStretch, Failure, FrameTime, LargestFlashArea, LenientOutcome, Limit,
};
use super::spans::{Counts, Found, Judged, OverTheLimit, Spans, union};
use super::stages::{DetectionStage, PhotometryStage, RedDetectionStage, detection_for};
use super::tier::{MovingTierUses, RedOverlap, TierState};

/// One kind of flash under one rule set, with the failures found so far.
#[derive(Debug)]
pub(super) struct KindState {
    pub(super) kind: FlashKind,
    /// The clause a failure of this kind breaks.
    pub(super) clause: &'static str,
    /// The index of the counting stage it reads.
    pub(super) counting: usize,
    pub(super) spans: Spans,
    pub(super) counts: Counts,
    /// The most pixels over the flash limit's count at a reported frame, and
    /// the first frame that had them. `None` while there were none.
    pub(super) largest: Option<(u64, FrameTime)>,
    /// The warnings for flashes within the area limit that are large in the
    /// view, where the area limit is a share of the frame.
    pub(super) in_view: Option<LargeInView>,
    /// Indexes of the independent synchronized red readings selected.
    pub(super) cohorts: Vec<usize>,
    /// For `FlashKind::Red`, the single-frame failure recorded on the newest frame (before
    /// `Spans::track` merges it) and whether an earlier cohort already supplied a synchronized
    /// area, enabling exact Pass-2 lazy `RedShare` failure reconstruction.
    pub(super) last_red_failure: Option<(Failure, bool)>,
}

impl KindState {
    pub(super) fn new(
        kind: FlashKind,
        clause: &'static str,
        counting: usize,
        in_view: Option<LargeInView>,
    ) -> Self {
        Self {
            kind,
            clause,
            counting,
            cohorts: Vec::new(),
            spans: Spans::default(),
            counts: Counts::default(),
            largest: None,
            in_view,
            last_red_failure: None,
        }
    }

    /// The count that was `found` with those of the synchronized readings.
    fn with_cohorts(
        &self,
        found: CountFound,
        red_cohorts: &[super::red_cohorts::Cohorts],
    ) -> CountFound {
        self.cohorts.iter().fold(found, |found, &index| {
            let cohort = &red_cohorts[index];
            let cap = u32::try_from(cohort.settings.cap).expect("a rule count fits in u32");
            found.or_reading(cohort.count, cap)
        })
    }

    /// Whether `pixels` over the flash limit's count are more than any
    /// reported frame before had.
    fn is_larger(&self, pixels: u64) -> bool {
        pixels > self.largest.map_or(0, |(largest, _)| largest)
    }
}

/// The scene changes of one rule set, with the failures found so far.
#[derive(Debug)]
pub(super) struct SceneState {
    pub(super) rule: SceneChangeRule,
    /// The index of the detection stage of the transitions it counts.
    pub(super) detection: usize,
    /// The index of the stage of the transitions between turning points,
    /// when the rule counts slow inversions.
    pub(super) turns: Option<usize>,
    pub(super) changes: SceneChanges,
    pub(super) spans: Spans,
    pub(super) counts: Counts,
    /// The most pixels of one scene change since the count last went over
    /// the limit, 0 while it is not over.
    pub(super) largest: u64,
    /// Pre-accumulated `(frame, rising, falling)` counts computed inside `measure_and_detect_fused`.
    pub(super) fused_counts: Option<(FrameNumber, u64, u64)>,
    /// The strong transitions between turning points that a batch found,
    /// with the number of the frame. They are `None` where they are no
    /// scene change.
    pub(super) fused_turns: Option<(FrameNumber, Option<StrongTurns>)>,
}

impl SceneState {
    /// The strong transitions between turning points of frame `number`, or
    /// `None` when they are known to be too few for a scene change or the
    /// rule does not ask.
    fn strong_turns(
        &mut self,
        number: FrameNumber,
        frame_pixels: u64,
        detections: &[DetectionStage],
        photometries: &[PhotometryStage],
        bands: &Bands,
    ) -> Option<StrongTurns> {
        let turns = self.turns?;
        if let Some((of, turns)) = self.fused_turns.take()
            && of == number
        {
            return turns;
        }
        let detection = &detections[detection_for(detections, turns)];
        if !detection.any_transition {
            return None;
        }
        if let Some([rising, falling]) = detection.dir_counts {
            let pixels = u64::try_from(rising + falling).expect("a pixel count fits in 64 bits");
            if !self.changes.is_most_of_the_frame(pixels, frame_pixels) {
                return None;
            }
        }
        let luminance = photometries[detection.photometry].luminance.now();
        let band_any = detection.band_any_slice();
        let (transitions, origins) = (&detection.transitions, &detection.origins);
        Some(
            self.changes
                .turns_of_frame(transitions, band_any, origins, luminance, bands),
        )
    }

    /// Takes the newest frame into `largest` and returns the area of its
    /// failure, or `None` while the count is not over the limit.
    /// `scene_change_pixels` is the frame's own scene change.
    ///
    /// It must see every frame the analysis reads, before the gate. A time
    /// range reports a failure that began in its margin from the range's
    /// first frame, and that frame can hold no scene change. Only `largest`
    /// carries the margin's scene changes into the reported area
    /// (`docs/adr/0173-a-scene-change-failure-in-a-time-range-takes-its-area-from-its-frames-before-the-range-too.md`).
    fn track_area(
        &mut self,
        window_from: FrameNumber,
        scene_change_pixels: Option<u64>,
    ) -> Option<u64> {
        let over_the_limit = self.changes.are_over_the_limit(window_from);
        self.largest = if over_the_limit {
            self.largest.max(scene_change_pixels.unwrap_or(0))
        } else {
            0
        };
        over_the_limit.then_some(self.largest)
    }
}

/// The flashes of one kind that move of one rule set, with the failures found
/// so far.
#[derive(Debug)]
pub(super) struct MovingCountState {
    pub(super) kind: FlashKind,
    pub(super) clause: &'static str,
    pub(super) merge_interval: Option<Interval>,
    pub(super) flashes: MovingFlashes,
    /// The parts of a frame that a batch found, with the number of the frame.
    pub(super) found: Option<(FrameNumber, Vec<Part>)>,
    pub(super) spans: Spans,
    /// The uses of the relaxed tier, when the rule set has one.
    pub(super) tier: Option<MovingTierUses>,
}

/// One rule set with what was found so far.
#[derive(Debug)]
pub(super) struct RuleState {
    pub(super) rule_set: RuleSet,
    /// Whether its findings join those of the state before it in the
    /// analysis's list: it counts the rule set's flashes under a second
    /// reading of luminance transitions, see
    /// [`crate::rule_set::LuminanceTransition::Either`], or its red flashes
    /// under the second red test.
    pub(super) joins_the_state_before: bool,
    /// Whether it measures the area limit in another field of a stated
    /// screen and joins the state of the rule set's own field, see
    /// `docs/adr/0445-a-stated-field-is-also-a-rectangle-as-tall-as-the-ten-degree-circle.md`.
    pub(super) other_field: bool,
    /// The place of the rule set in the selection, which orders the results.
    pub(super) selection: usize,
    /// The photometric model its verdict is measured with.
    pub(super) photometric_model: PhotometricModel,
    /// The rule set's numbers it measures with.
    pub(super) numbers: Numbers,
    /// The level of light that decides between this state and the one of
    /// the same rule set with its other numbers, when the rule set has one
    /// for the content.
    pub(super) decided_by: Option<DecidingLevel>,
    /// The index of the detection stage of its luminance transitions.
    pub(super) detection: usize,
    /// The index of the detection stage of its red transitions.
    pub(super) red_detection: usize,
    /// The red test its red rule goes by. The state of the second red test
    /// judges red flashes alone: the luminance flashes are the first
    /// state's, see
    /// `docs/adr/0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md`.
    pub(super) red_test: RedTest,
    /// The window its area limit is measured in, or `None` for the whole
    /// frame.
    pub(super) window: Option<Window>,
    /// An upper bound on concurrent flashing for rules that require it.
    pub(super) small_bursts: Option<[SmallBursts; 2]>,
    /// Luminance flashes, then red flashes: the order of two failures that
    /// begin at the same frame.
    pub(super) kinds: [KindState; 2],
    /// Takes the place of the flash limit for luminance flashes.
    pub(super) tier: Option<TierState>,
    pub(super) scene: Option<SceneState>,
    /// Its flashes that move across the picture, in the order of `kinds`.
    pub(super) moving_counts: [Option<MovingCountState>; 2],
    /// Its pattern rule with what was found, when the text has one.
    pub(super) pattern: Option<PatternRuleState>,
    /// Its warnings for extended flashing, when the text names it: of luminance flashes, then of
    /// red flashes, in the order of `kinds`. Each kind is near the limit on its own, as each
    /// kind fails on its own, see
    /// `docs/adr/0448-extended-flashing-times-red-flashes-apart-from-luminance-flashes.md`.
    pub(super) extended: [Option<ExtendedFlashingState>; 2],
    /// Its warning for a possible flash on a moving object, which the first
    /// state of the rule set has.
    pub(super) moving: Option<MovingFlashState>,
    /// The lenient readings it evaluates, each once, see
    /// `docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md`.
    pub(super) evaluated: Vec<LenientReading>,
    /// The frames whose pixels over a limit it hands out, when a
    /// [`Marker`](super::Marker) asked for some.
    pub(super) marking: Option<Marking>,
}

/// A level of light that decides which numbers a rule set's verdict is
/// measured with, see [`RuleSet::hdr_numbers_above_cd_m2`].
#[derive(Clone, Copy, Debug)]
pub(super) struct DecidingLevel {
    /// The index of the photometry stage that watches it.
    pub(super) photometry: usize,
    /// In units of 1/65,536 cd/m2.
    pub(super) luminance: u32,
}

/// Precomputed Trace Phase 1b failure details (`over`, `against_black`, optional balance, optional focus).
pub(super) type TraceBatchFailure = (
    OverTheLimit,
    bool,
    Option<BalancedTransitions>,
    Option<(u32, Bounds)>,
);

impl RuleState {
    /// Collects each kind's timeline in kind order, closing its final frame,
    /// and the kinds whose final stretch holds the moment it ends at.
    pub(super) fn finish_counts(
        &mut self,
        end: Option<i64>,
        range_end: Option<i64>,
    ) -> (Vec<CountStretch>, Vec<CountKind>) {
        let mut stretches = Vec::new();
        let mut held = Vec::new();
        let counts = self
            .kinds
            .iter_mut()
            .map(|state| &mut state.counts)
            .chain(self.scene.iter_mut().map(|scene| &mut scene.counts));
        for counts in counts {
            let (finished, holds) = core::mem::take(counts).finish(end, range_end);
            stretches.extend(finished);
            held.extend(holds);
        }
        (stretches, held)
    }

    /// Whether the rule set's result comes from this state once the video
    /// has ended: always, unless a level of light decides between it and the
    /// state with the other numbers.
    pub(super) fn gives_the_result(&self, photometries: &[PhotometryStage]) -> bool {
        self.decided_by.is_none_or(|level| {
            let exceeded = photometries[level.photometry].exceeded(level.luminance);
            exceeded == (self.numbers == Numbers::Hdr)
        })
    }

    /// Whether the state can no longer give the result, whatever frames
    /// follow: it measures with the numbers for SDR content, and a pixel
    /// already went above its level.
    pub(super) fn ruled_out(&self, photometries: &[PhotometryStage]) -> bool {
        self.decided_by.is_some_and(|level| {
            self.numbers == Numbers::Sdr && photometries[level.photometry].exceeded(level.luminance)
        })
    }

    /// The pixels of the region the area limit is a share of.
    fn region_pixels(&self, frame_pixels: u64) -> u64 {
        self.window.map_or(frame_pixels, Window::field_pixels)
    }

    /// What the lenient readings the rule set evaluates do to a failure of
    /// `kind` at `frame`, whose flash area `area`, with at least `runs` runs
    /// in the stage's rings, breaks the flash limit under the reading
    /// seizurecheck applies.
    fn lenient_flash_failure(
        &self,
        kind: FlashKind,
        area: FlashArea,
        runs: usize,
        frame: &mut CountedFrame<'_>,
    ) -> LenientOutcome {
        let apart = self.rule_set.leading_edges_apart();
        LenientOutcome::of_frame(&self.evaluated, |readings| {
            if kind == FlashKind::Red && !self.reads_red_under(readings) {
                return false;
            }
            let pixels = run_readings(readings);
            let in_frames = readings.contains(LenientReading::LeadingEdgesFramesApart {
                frames: PACING_FRAMES,
            });
            if pixels == RunReadings::default() && !in_frames {
                return true;
            }
            let detailed = match apart {
                Some(apart) => frame.area_with_edges_apart(apart).counted(in_frames),
                None => frame.area_under_readings(runs),
            };
            // The same pixels break the limit as under the reading applied.
            if detailed.pixels_under(pixels) == area.pixels {
                return true;
            }
            self.over_under(detailed, pixels, runs, frame)
        })
    }

    /// Whether the state has a red flash rule under `readings`: none
    /// without a red rule, and none for the second red test where the red
    /// share is read in the content's own primaries alone.
    pub(super) fn reads_red_under(&self, readings: Readings) -> bool {
        let own_primaries_alone = self.red_test == RedTest::Bt709
            && readings.contains(LenientReading::RedShareInOwnPrimariesAlone);
        !(readings.contains(LenientReading::NoRedRule) || own_primaries_alone)
    }

    /// Whether the pixels of `area` that are over the limit under `pixels`
    /// break the area limit.
    fn over_under(
        &self,
        area: FlashArea,
        pixels: RunReadings,
        runs: usize,
        frame: &mut CountedFrame<'_>,
    ) -> bool {
        let flash = &self.rule_set.luminance_flash;
        let kept = area.pixels_under(pixels);
        match (flash.area_test(), self.window) {
            (AreaTest::EachTransition, _) => kept > 0,
            (AreaTest::FlashArea, None) => flash.area.is_exceeded(kept, frame.pixels()),
            (AreaTest::FlashArea, Some(window)) => {
                if !flash.area.is_exceeded(kept, window.field_pixels()) {
                    return false;
                }
                // No published rule set measures its area limit in a window
                // and reads leading edges leniently. The window search knows
                // no such reading, so the failure is said to stay.
                if pixels.leading_edges_apart {
                    return true;
                }
                frame.any_window_exceeds(
                    runs,
                    pixels,
                    window,
                    area.bounds.map(|b| (kept, b)),
                    |count| {
                        flash
                            .area
                            .is_exceeded(u64::from(count), window.field_pixels())
                    },
                )
            }
        }
    }

    /// Whether the flash area `area` of `frame` breaks the limits, and with
    /// how many pixels. `area` holds the pixels with at least `runs` runs in
    /// the rings of the stage that counted the frame.
    fn measure(
        &self,
        kind: FlashKind,
        area: FlashArea,
        runs: usize,
        frame: &mut CountedFrame<'_>,
    ) -> Option<OverTheLimit> {
        // A red flash has the area limit of the luminance flash.
        let flash = &self.rule_set.luminance_flash;
        match (flash.area_test(), self.window) {
            // Every counted transition has passed the area limit already.
            (AreaTest::EachTransition, _) => {
                let bounds = area.bounds?;
                if self.only_small_bursts(kind, frame) {
                    return None;
                }
                Some(OverTheLimit {
                    area_pixels: area.pixels,
                    bounds,
                    window: None,
                })
            }
            (AreaTest::FlashArea, None) => {
                let bounds = area.bounds?;
                if self.only_small_bursts(kind, frame)
                    || !flash.area.is_exceeded(area.pixels, frame.pixels())
                {
                    return None;
                }
                Some(OverTheLimit {
                    area_pixels: area.pixels,
                    bounds,
                    window: None,
                })
            }
            (AreaTest::FlashArea, Some(window)) => {
                // Where the whole flash area is within the limit, no window
                // holds more of it.
                if !flash.area.is_exceeded(area.pixels, window.field_pixels()) {
                    return None;
                }
                if self.only_small_bursts(kind, frame) {
                    return None;
                }
                let (pixels, place) = frame.densest_window_if_exceeds(
                    runs,
                    RunReadings::default(),
                    window,
                    area.bounds.map(|b| (area.pixels, b)),
                    |count| {
                        flash
                            .area
                            .is_exceeded(u64::from(count), window.field_pixels())
                    },
                )?;
                let bounds = area.bounds.or_else(|| frame.area_with(runs).bounds)?;
                Some(OverTheLimit {
                    area_pixels: u64::from(pixels),
                    bounds,
                    window: Some(place),
                })
            }
        }
    }
}

/// What a rule set does with a frame that one of its counting stages has
/// counted.
impl RuleState {
    /// Whether the state judges flashes of `kind`. The state of the second
    /// red test judges red flashes alone: the luminance flashes are those of
    /// the first state of its rule set.
    pub(super) fn judges(&self, kind: FlashKind) -> bool {
        self.red_test == RedTest::Own || kind == FlashKind::Red
    }

    /// Exact equivalent of [`Self::take_counted`] for a frame of a band-persistent
    /// batch where `window.is_none()`, `small_bursts.is_none()`, and `area_test() == FlashArea`,
    /// handling both passing and failing (including NHK relaxed-tier) frames directly from
    /// precomputed Phase-1 snapshots with zero `Counter`/`Bands` queries.
    #[expect(
        clippy::too_many_arguments,
        reason = "batch frame metadata, counting stage, precomputed near/over snapshots, cohorts, clock and gate"
    )]
    pub(super) fn take_counted_batch(
        &mut self,
        counting_idx: usize,
        counting_for: &[usize],
        stage: &super::counting::CountingStage,
        number: FrameNumber,
        at: FrameTime,
        window_from: FrameNumber,
        frame_pixels: u64,
        near_area: Option<FlashArea>,
        over_snap: Option<&BatchOverSnap>,
        balanced: Option<BalancedTransitions>,
        red_overlap: RedOverlap,
        red_cohorts: &[super::red_cohorts::Cohorts],
        clock: Option<&Clock>,
        gate: super::Gate,
    ) {
        let hist_totals: [u64; 12] =
            core::array::from_fn(|i| stage.counter.hist_total_at(i).unwrap_or(0));
        self.take_counted_batch_hist(
            counting_idx,
            counting_for,
            &hist_totals,
            number,
            at,
            window_from,
            frame_pixels,
            near_area,
            over_snap,
            balanced,
            red_overlap,
            red_cohorts,
            clock,
            None,
            gate,
        );
    }

    /// Whether a kind of flash that reads the counting stage `counting_idx`
    /// has as many transitions as its rings can tell on enough pixels, whose
    /// number at each count is in `hist_totals`. Without `slices` the tally
    /// begins one transition earlier, so that it only has to go on when its
    /// number is read. [`CountingStage::tallied_from`] says the same of one pixel.
    pub(super) fn needs_tally(
        &self,
        counting_idx: usize,
        counting_for: &[usize],
        hist_totals: &[u64; 12],
        frame_pixels: u64,
        slices: bool,
    ) -> bool {
        let area = &self.rule_set.luminance_flash.area;
        self.kinds.iter().any(|state| {
            counting_for[state.counting] == counting_idx
                && self.judges(state.kind)
                && area.is_exceeded(
                    hist_totals
                        [self.count_and_cap(state.kind).1 as usize - 2 + usize::from(slices)],
                    frame_pixels,
                )
        })
    }

    /// The first of the next frames, counted from 1, that can need a tally of
    /// the counting stage `counting_idx`, where `total_at` gives the pixels
    /// with more runs than each place. A pixel starts at most one run a frame.
    pub(super) fn frames_to_a_tally(
        &self,
        counting_idx: usize,
        counting_for: &[usize],
        total_at: impl Fn(usize) -> u64,
        frame_pixels: u64,
    ) -> usize {
        let area = &self.rule_set.luminance_flash.area;
        self.kinds
            .iter()
            .filter(|state| counting_for[state.counting] == counting_idx)
            .filter(|state| self.judges(state.kind))
            .map(|state| {
                let place = self.count_and_cap(state.kind).1 as usize - 2;
                (1..=place)
                    .find(|&frames| area.is_exceeded(total_at(place - frames), frame_pixels))
                    .unwrap_or(place + 1)
            })
            .min()
            .unwrap_or(usize::MAX)
    }

    /// The kind of count of the flashes of `kind`, and the largest count its
    /// rings tell.
    fn count_and_cap(&self, kind: FlashKind) -> (CountKind, u32) {
        match kind {
            FlashKind::Luminance => (
                CountKind::Luminance,
                luminance_limits_asked(&self.rule_set)[0] + 1,
            ),
            FlashKind::Red => (
                CountKind::Red,
                self.rule_set.luminance_flash.transition_limit() + 1,
            ),
        }
    }

    /// Whether a frame is near the limit of the warning for extended flashing of the flashes at
    /// `kinds[kind_index]`, whose counter has `hist_totals` pixels with each number of runs or
    /// more.
    fn is_near(&self, kind_index: usize, hist_totals: &[u64; 12], frame_pixels: u64) -> bool {
        self.extended[kind_index].as_ref().is_some_and(|extended| {
            let rule = extended.rule();
            rule.is_near(
                &self.rule_set.luminance_flash.area,
                hist_totals[runs_over(rule.near_limit()) - 1],
                hist_totals[self.runs_over_the_flash_limit() - 1],
                self.region_pixels(frame_pixels),
            )
        })
    }

    /// Adds to `needed` what the warnings of this rule set for extended flashing need
    /// to know of the bounds of the next `frames`, which the counter at `counting_idx` counted.
    pub(super) fn add_bounds_needed(
        &self,
        counting_idx: usize,
        counting_for: &[usize],
        frames: &[(FrameTime, [u64; 12])],
        frame_pixels: u64,
        needed: &mut [BoundsNeeded],
    ) {
        for (kind_index, state) in self.kinds.iter().enumerate() {
            let Some(extended) = &self.extended[kind_index] else {
                continue;
            };
            if counting_for[state.counting] != counting_idx {
                continue;
            }
            let near = frames.iter().map(|&(at, ref hist_totals)| {
                (at, self.is_near(kind_index, hist_totals, frame_pixels))
            });
            for (needed, also) in needed.iter_mut().zip(extended.bounds_needed(near)) {
                *needed = needed.and(also);
            }
        }
    }

    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "batched Phase-2 rule advance reads snapshotted histograms for pipelined p1b || p1"
    )]
    pub(super) fn take_counted_batch_hist(
        &mut self,
        counting_idx: usize,
        counting_for: &[usize],
        hist_totals: &[u64; 12],
        number: FrameNumber,
        at: FrameTime,
        window_from: FrameNumber,
        frame_pixels: u64,
        near_area: Option<FlashArea>,
        over_snap: Option<&BatchOverSnap>,
        balanced: Option<BalancedTransitions>,
        red_overlap: RedOverlap,
        red_cohorts: &[super::red_cohorts::Cohorts],
        clock: Option<&Clock>,
        tallied: Option<&PixelsPerCount>,
        gate: super::Gate,
    ) {
        let reported = gate.reports(at);
        let judges_luminance = self.judges(FlashKind::Luminance);
        let reads = |state: &KindState| {
            counting_for[state.counting] == counting_idx
                && (judges_luminance || state.kind != FlashKind::Luminance)
        };
        let fail_runs = self.runs_over_the_flash_limit();
        for kind_index in 0..self.kinds.len() {
            if !reads(&self.kinds[kind_index]) {
                continue;
            }
            let is_near = self.is_near(kind_index, hist_totals, frame_pixels);
            if let Some(extended) = &mut self.extended[kind_index] {
                let near = if is_near {
                    let area =
                        near_area.expect("batch precomputed near area when the frame is near");
                    area.bounds.map(|bounds| Near {
                        area_pixels: area.pixels,
                        bounds,
                    })
                } else {
                    None
                };
                extended.track(at, near, reported);
            }
        }
        let flash = &self.rule_set.luminance_flash;
        let region_pixels = self.region_pixels(frame_pixels);
        for kind_index in 0..self.kinds.len() {
            if !reads(&self.kinds[kind_index]) {
                continue;
            }
            let kind_state = &self.kinds[kind_index];
            let (count_kind, cap) = self.count_and_cap(kind_state.kind);
            let found = if reported {
                let mut low = 0_u32;
                let mut high = cap;
                while low < high {
                    let middle = low + (high - low).div_ceil(2);
                    let runs = usize::try_from(middle).expect("a count fits in usize");
                    let pixels = hist_totals[runs - 1];
                    if flash.area.is_exceeded(pixels, frame_pixels) {
                        low = middle;
                    } else {
                        high = middle - 1;
                    }
                }
                let found = match tallied {
                    Some(pixels) if low == cap => largest_in_frame(pixels, flash, frame_pixels),
                    _ => stopped_at(low, cap),
                };
                kind_state.with_cohorts(found, red_cohorts)
            } else {
                CountFound::default()
            };
            self.kinds[kind_index]
                .counts
                .take(count_kind, at.timestamp, found);

            let kind = self.kinds[kind_index].kind;
            let active_fail = hist_totals[fail_runs - 1];
            if reported && self.kinds[kind_index].is_larger(active_fail) {
                self.kinds[kind_index].largest = Some((active_fail, at));
            }
            if let Some(in_view) = &mut self.kinds[kind_index].in_view {
                let large = (reported && in_view.is_large(active_fail)).then(|| {
                    over_snap
                        .expect("batch precomputed the over snapshot of an area large in the view")
                        .area
                });
                in_view.track(
                    at,
                    large.and_then(|area| area.bounds.map(|bounds| (area.pixels, bounds))),
                );
            }
            let over_limit = flash.area.is_exceeded(active_fail, frame_pixels);

            if kind == FlashKind::Luminance
                && let Some(tier) = &mut self.tier
            {
                if over_limit {
                    let snap = over_snap
                        .expect("batch precomputed over snapshot when active exceeds limit");
                    tier.take_counted_batch(
                        &self.rule_set.luminance_flash,
                        snap,
                        balanced,
                        red_overlap,
                        frame_pixels,
                        number,
                        at,
                        window_from,
                        clock.expect("tiered batch frame passes clock"),
                        gate,
                    );
                } else {
                    tier.take_not_over();
                }
                continue;
            }

            let kind_state = &self.kinds[kind_index];
            let found = Found {
                kind,
                clause: kind_state.clause,
                limit: Limit::Flashes,
                transitions: flash.transition_limit() + 1,
            };
            let failure = if over_limit {
                let snap =
                    over_snap.expect("batch precomputed over snapshot when active exceeds limit");
                let area = snap.area;
                area.bounds.map(|bounds| {
                    let over = OverTheLimit {
                        area_pixels: area.pixels,
                        bounds,
                        window: None,
                    };
                    let lenient = LenientOutcome::of_frame(&self.evaluated, |readings| {
                        if kind == FlashKind::Red && !self.reads_red_under(readings) {
                            return false;
                        }
                        let pixels = run_readings(readings);
                        if pixels == RunReadings::default() {
                            return true;
                        }
                        let kept = area.pixels_under(pixels);
                        if kept == area.pixels {
                            return true;
                        }
                        flash.area.is_exceeded(kept, frame_pixels)
                    });
                    let bal = if kind == FlashKind::Luminance {
                        balanced
                    } else {
                        None
                    };
                    found.failure(at, over, region_pixels, bal, lenient)
                })
            } else {
                None
            };
            let synchronized = kind_state
                .cohorts
                .iter()
                .find_map(|&index| red_cohorts[index].area);
            let combined = match synchronized {
                Some(area) => {
                    let simultaneous = found.failure(
                        at,
                        area,
                        region_pixels,
                        None,
                        LenientOutcome::of_frame(&self.evaluated, |readings| {
                            self.reads_red_under(readings)
                        }),
                    );
                    Some(simultaneous.with_synchronized_area(failure))
                }
                None => failure,
            };
            let gated = gate.pass(combined);
            if kind == FlashKind::Red {
                self.kinds[kind_index].last_red_failure =
                    gated.map(|f| (f, synchronized.is_some()));
            }
            self.kinds[kind_index].spans.track(gated);
        }
    }

    /// Fast path for a resolved WCAG frame (passing or failing) from zero-rollback `Phase 1b`,
    /// tracking both `count` and any flash failure without touching `Counter`/`Bands`.
    #[expect(
        clippy::too_many_arguments,
        reason = "precomputed WCAG Phase 1b count and optional failing-window details"
    )]
    pub(super) fn take_counted_wcag_batch_resolved(
        &mut self,
        counting_idx: usize,
        counting_for: &[usize],
        at: FrameTime,
        count: CountFound,
        failure: Option<(OverTheLimit, bool, Option<BalancedTransitions>)>,
        red_cohorts: &[super::red_cohorts::Cohorts],
        gate: super::Gate,
    ) {
        let judges_luminance = self.judges(FlashKind::Luminance);
        let reported = gate.reports(at);
        for kind_index in 0..self.kinds.len() {
            let kind_state = &self.kinds[kind_index];
            if counting_for[kind_state.counting] != counting_idx
                || (!judges_luminance && kind_state.kind == FlashKind::Luminance)
            {
                continue;
            }
            let region_pixels = self.window.expect("WCAG rule has window").field_pixels();
            debug_assert!(self.tier.is_none());
            debug_assert!(self.extended.iter().all(Option::is_none));
            let kind = kind_state.kind;
            let clause = kind_state.clause;
            let is_red = kind == FlashKind::Red;
            let count_kind = if is_red {
                CountKind::Red
            } else {
                CountKind::Luminance
            };
            let found = if reported {
                kind_state.with_cohorts(count, red_cohorts)
            } else {
                CountFound::default()
            };
            self.kinds[kind_index]
                .counts
                .take(count_kind, at.timestamp, found);
            let found = Found {
                kind,
                clause,
                limit: Limit::Flashes,
                transitions: self.rule_set.luminance_flash.transition_limit() + 1,
            };
            let fail = failure.map(|(over, without_paused_exceeds, balanced)| {
                let lenient = LenientOutcome::of_frame(&self.evaluated, |readings| {
                    (!is_red || self.reads_red_under(readings))
                        && (run_readings(readings) == RunReadings::default()
                            || without_paused_exceeds)
                });
                let bal = if is_red { None } else { balanced };
                found.failure(at, over, region_pixels, bal, lenient)
            });
            let synchronized = self.kinds[kind_index]
                .cohorts
                .iter()
                .find_map(|&index| red_cohorts[index].area);
            let combined = match synchronized {
                Some(area) => {
                    let simultaneous = found.failure(
                        at,
                        area,
                        region_pixels,
                        None,
                        LenientOutcome::of_frame(&self.evaluated, |readings| {
                            self.reads_red_under(readings)
                        }),
                    );
                    Some(simultaneous.with_synchronized_area(fail))
                }
                None => fail,
            };
            let mut gated = gate.pass(combined);
            self.check_red_onset(&mut gated);
            if is_red {
                self.kinds[kind_index].last_red_failure =
                    gated.map(|f| (f, synchronized.is_some()));
            }
            self.kinds[kind_index].spans.track(gated);
        }
    }

    /// Returns whether any kind reading `counting_idx` currently has an open failure span.
    pub(super) fn has_open_span_for(&self, counting_idx: usize, counting_for: &[usize]) -> bool {
        self.kinds
            .iter()
            .any(|ks| counting_for[ks.counting] == counting_idx && ks.spans.open.is_some())
    }

    /// Exact equivalent of [`Self::take_counted`] for Trace 2024's luminance `SynchronyGate`
    /// stage when `Phase 1b` pre-resolved `(count, failure, focus)` for a decided frame.
    #[expect(
        clippy::too_many_arguments,
        reason = "precomputed Trace Phase 1b count, optional failure details and focus window"
    )]
    pub(super) fn take_counted_trace_batch_resolved(
        &mut self,
        counting_idx: usize,
        counting_for: &[usize],
        at: FrameTime,
        count: CountFound,
        failure: Option<TraceBatchFailure>,
        frame_pixels: u64,
        gate: super::Gate,
    ) {
        let judges_luminance = self.judges(FlashKind::Luminance);
        let reported = gate.reports(at);
        for kind_index in 0..self.kinds.len() {
            let kind_state = &self.kinds[kind_index];
            if counting_for[kind_state.counting] != counting_idx
                || (!judges_luminance && kind_state.kind == FlashKind::Luminance)
            {
                continue;
            }
            debug_assert!(self.tier.is_none());
            debug_assert!(self.extended.iter().all(Option::is_none));
            debug_assert_eq!(kind_state.cohorts, Vec::<usize>::new());
            let region_pixels = self.region_pixels(frame_pixels);
            let kind = kind_state.kind;
            let clause = kind_state.clause;
            let is_red = kind == FlashKind::Red;
            let count_kind = if is_red {
                CountKind::Red
            } else {
                CountKind::Luminance
            };
            let count = if reported {
                count
            } else {
                CountFound::default()
            };
            self.kinds[kind_index]
                .counts
                .take(count_kind, at.timestamp, count);
            let mut focus_pixels = None;
            let fail = failure.and_then(|(over, without_paused_exceeds, balanced, focus)| {
                let found = Found {
                    kind,
                    clause,
                    limit: Limit::Flashes,
                    transitions: self.rule_set.luminance_flash.transition_limit() + 1,
                };
                let lenient = LenientOutcome::of_frame(&self.evaluated, |readings| {
                    (!is_red || self.reads_red_under(readings))
                        && (run_readings(readings) == RunReadings::default()
                            || without_paused_exceeds)
                });
                let bal = if is_red { None } else { balanced };
                let mut f =
                    gate.pass(Some(found.failure(at, over, region_pixels, bal, lenient)))?;
                if let Some((px, place)) = focus
                    && self.rule_set.id == RuleSetId::Trace2024
                    && self.kinds[kind_index].spans.open.is_none()
                {
                    f.focus = Some(place);
                    focus_pixels = Some(px);
                }
                Some(f)
            });
            let spans = &mut self.kinds[kind_index].spans;
            spans.track(fail);
            if let (Some(pixels), Some(open)) = (focus_pixels, &mut spans.open) {
                open.focus_pixels = pixels;
            }
        }
    }

    /// Exact equivalent of [`Self::take_counted`] for an intermediate frame of a
    /// band-persistent batch where `window.is_none()`, `small_bursts.is_none()`,
    /// and every stage's fail-place active count is proven `<= area limit`
    /// (which also proves `tier.over == false` when `tier.is_some()`). `view_area`
    /// has the flash area where it can be large in the view.
    #[expect(
        clippy::too_many_arguments,
        reason = "batch frame metadata, counting stage, precomputed areas, cohorts and gate"
    )]
    pub(super) fn take_counted_batch_intermediate(
        &mut self,
        counting_idx: usize,
        counting_for: &[usize],
        stage: &super::counting::CountingStage,
        at: FrameTime,
        frame_pixels: u64,
        near_area: Option<FlashArea>,
        view_area: Option<&BatchOverSnap>,
        red_cohorts: &[super::red_cohorts::Cohorts],
        gate: super::Gate,
    ) {
        self.take_counted_batch(
            counting_idx,
            counting_for,
            stage,
            0,
            at,
            0,
            frame_pixels,
            near_area,
            view_area,
            None,
            RedOverlap::None,
            red_cohorts,
            None,
            gate,
        );
    }

    /// Holds `frame` against the limits of every kind of flash whose
    /// counting stage counted it, and takes it into the rule set's failures,
    /// warnings and counts. `reads` says whether a kind reads that stage.
    pub(super) fn take_counted(
        &mut self,
        frame: &mut CountedFrame<'_>,
        reads: impl Fn(&KindState) -> bool,
    ) {
        let judges_luminance = self.judges(FlashKind::Luminance);
        let reads = |state: &KindState| {
            reads(state) && (judges_luminance || state.kind != FlashKind::Luminance)
        };
        for kind_index in 0..self.kinds.len() {
            if reads(&self.kinds[kind_index]) {
                self.track_extended_flashing(kind_index, frame);
            }
        }
        for kind_index in 0..self.kinds.len() {
            if reads(&self.kinds[kind_index]) {
                self.judge_kind(kind_index, frame);
            }
        }
    }

    /// Holds `frame` against the limits of the kind of flash at
    /// `kinds[kind_index]`, whose counting stage counted it.
    ///
    /// [`Self::measure`] says whether the flash area of the kind breaks the
    /// rule set's flash limit. Where the rule set has a relaxed tier, the
    /// tier decides for luminance flashes in place of the flash limit.
    fn judge_kind(&mut self, kind_index: usize, frame: &mut CountedFrame<'_>) {
        let kind = self.kinds[kind_index].kind;
        self.track_largest_area(kind_index, frame);
        self.track_large_in_view(kind_index, frame);
        let tiered = kind == FlashKind::Luminance && self.tier.is_some();
        let over = if tiered {
            None
        } else {
            let runs = self.runs_over_the_flash_limit();
            self.measure(kind, frame.counted.area, runs, frame)
        };
        self.track_count(kind_index, (!tiered).then_some(over.is_some()), frame);
        if let (FlashKind::Luminance, Some(tier)) = (kind, &mut self.tier) {
            tier.take_counted(
                &self.rule_set.luminance_flash,
                self.detection,
                frame,
                self.marking.as_mut(),
            );
            return;
        }
        self.track_flash_failure(kind_index, over, frame);
    }

    /// Takes the pixels of `frame` over the flash limit's count into the
    /// largest flash area of the kind of flash at `kinds[kind_index]`.
    fn track_largest_area(&mut self, kind_index: usize, frame: &CountedFrame<'_>) {
        let pixels = frame.counted.area.pixels;
        let state = &self.kinds[kind_index];
        if state.is_larger(pixels)
            && frame.is_reported()
            && self.measures_the_largest_area()
            && !self.only_small_bursts(state.kind, frame)
        {
            self.kinds[kind_index].largest = Some((pixels, frame.counted.arrival.at));
        }
    }

    /// Takes the flash area of `frame` into the warnings for flashes that are
    /// large in the view, for the kind of flash at `kinds[kind_index]`. The
    /// stage measured the rectangle around an area this large.
    fn track_large_in_view(&mut self, kind_index: usize, frame: &CountedFrame<'_>) {
        let small_bursts = self.only_small_bursts(self.kinds[kind_index].kind, frame);
        let Some(in_view) = &mut self.kinds[kind_index].in_view else {
            return;
        };
        let area = frame.counted.area;
        let large = area
            .bounds
            .filter(|_| in_view.is_large(area.pixels) && frame.is_reported() && !small_bursts)
            .map(|bounds| (area.pixels, bounds));
        in_view.track(frame.counted.arrival.at, large);
    }

    /// Whether the rule set has a largest flash area. Only an area limit that
    /// is a share of the whole frame has one: the pixels are counted for every
    /// frame already, and the most in a window are not.
    fn measures_the_largest_area(&self) -> bool {
        self.window.is_none() && self.rule_set.luminance_flash.area_test() == AreaTest::FlashArea
    }

    /// The largest flash area of each kind, of `frame_pixels`, or `None` where
    /// the rule set does not measure it.
    pub(super) fn largest_flash_areas(&self, frame_pixels: u64) -> Option<Vec<LargestFlashArea>> {
        if !self.measures_the_largest_area() {
            return None;
        }
        let areas = self
            .kinds
            .iter()
            .filter_map(|state| {
                state.largest.map(|(area_pixels, at)| LargestFlashArea {
                    kind: state.kind,
                    at,
                    area_pixels,
                    region_pixels: frame_pixels,
                })
            })
            .collect();
        Some(areas)
    }

    /// Takes the reported transition count of `frame` into the count
    /// timeline of the kind of flash at `kinds[kind_index]`: the largest run
    /// count that enough pixels support, and 0 at a frame the result does not
    /// report. The rings tell it up to their cap, the stage's tally above
    /// that, see `docs/adr/0532-a-failure-reports-its-highest-count.md`. `over_the_flash_limit`
    /// says whether the frame's flash area breaks the flash limit, where
    /// the flash limit decides for the kind and [`Self::measure`] has said
    /// so. See `docs/adr/0248-whole-video-counts-require-the-rules-area.md`.
    fn track_count(
        &mut self,
        kind_index: usize,
        over_the_flash_limit: Option<bool>,
        frame: &mut CountedFrame<'_>,
    ) {
        let state = &self.kinds[kind_index];
        let (count_kind, cap) = self.count_and_cap(state.kind);
        // This qualification belongs to this rule, kind and arrival,
        // including its area limit and window. Reuse it only at the run
        // count the stage measured. NHK's luminance cap is eleven, not
        // the ordinary seven.
        let supported_at_cap =
            over_the_flash_limit.filter(|_| cap == frame.stage.transition_limit + 1);
        let count = self.largest_count(state.kind, cap, supported_at_cap, frame);
        // Asks for the tally as soon as the count is one below the first count
        // over the limit, also in the frames read before a time range.
        // `CountingStage::tallied_from` says at which count a band begins.
        if count > 0 && count + 1 >= cap {
            frame.tally_runs();
        }
        let found = if !frame.is_reported() {
            CountFound::default()
        } else if count == cap {
            let found = frame.largest_tallied(&self.rule_set.luminance_flash, self.window);
            state.with_cohorts(found, frame.red_cohorts)
        } else {
            state.with_cohorts(stopped_at(count, cap), frame.red_cohorts)
        };
        self.kinds[kind_index]
            .counts
            .take(count_kind, frame.counted.arrival.at.timestamp, found);
    }

    /// When two small bursts cease to cover the changes, a count from
    /// earlier frames can fail without any new transition in the flash area.
    fn check_red_onset(&self, failure: &mut Option<Failure>) {
        if let Some(failure) = failure
            && failure.kind == FlashKind::Red
            && failure.red_transition.is_none()
            && self
                .small_bursts
                .as_ref()
                .is_some_and(|[_, red]| red.previously_within_limit)
        {
            failure.red_transition = Some(super::RedTransition::NoCommonPair);
        }
    }

    /// Takes `frame` into the failures of the flash limit for the kind of
    /// flash at `kinds[kind_index]`. A failure at the frame opens or extends
    /// a span when the result reports the frame, and no failure closes the
    /// open span. `over` is the frame's flash area where it breaks the flash
    /// limit.
    fn track_flash_failure(
        &mut self,
        kind_index: usize,
        over: Option<OverTheLimit>,
        frame: &mut CountedFrame<'_>,
    ) {
        let (raw_failure, had_sync) = self.flash_failure_with_sync(kind_index, over, frame);
        if let (Some(marking), Some(failure)) = (&mut self.marking, &raw_failure)
            && marking.wants(failure.start)
        {
            let over = frame.over_the_limit();
            // A synchronized area has pixels of its own, which no ring holds.
            let is_over = (!had_sync).then_some(|pixel| over.is_some_and(|over| over.has(pixel)));
            marking.mark(failure, frame.counted.area.pixels, is_over);
        }
        let mut failure = frame.gate.pass(raw_failure);
        self.check_red_onset(&mut failure);
        let mut focus_pixels = None;
        // Focus belongs to the first reported frame, which the still shows.
        // Why: docs/adr/0253-trace-focus-shows-the-first-reported-failing-frame.md.
        if let Some(failure) = &mut failure
            && self.rule_set.id == RuleSetId::Trace2024
            && self.kinds[kind_index].spans.open.is_none()
            && let Some(window) = self.window
        {
            let runs = self.runs_over_the_flash_limit();
            let active = frame
                .counted
                .area
                .bounds
                .map(|b| (frame.counted.area.pixels, b));
            let (pixels, place) =
                frame.densest_window(runs, RunReadings::default(), window, active);
            failure.focus = Some(place);
            focus_pixels = Some(pixels);
        }
        if self.kinds[kind_index].kind == FlashKind::Red {
            self.kinds[kind_index].last_red_failure = failure.map(|f| (f, had_sync));
        }
        let spans = &mut self.kinds[kind_index].spans;
        spans.track(failure);
        // A focus was measured for the failure that has just opened a span.
        if let (Some(pixels), Some(open)) = (focus_pixels, &mut spans.open) {
            open.focus_pixels = pixels;
        }
    }

    /// The failure of the flash limit at `frame` for the kind of flash at
    /// `kinds[kind_index]`, whether or not the result reports the frame.
    /// `over` is the frame's flash area where it breaks the flash limit, and
    /// the failure says what the lenient readings do to it
    /// (`docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md`).
    ///
    /// A synchronized red reading that found an area over the limit makes a
    /// failure of its own, which takes the area of the sampled one in, see
    /// `docs/adr/0280-count-synchronized-single-channel-red-excursions.md`.
    fn flash_failure_with_sync(
        &self,
        kind_index: usize,
        over: Option<OverTheLimit>,
        frame: &mut CountedFrame<'_>,
    ) -> (Option<Failure>, bool) {
        let state = &self.kinds[kind_index];
        let Counted { arrival, area, .. } = frame.counted;
        let found = Found {
            kind: state.kind,
            clause: state.clause,
            limit: Limit::Flashes,
            transitions: self.rule_set.luminance_flash.transition_limit() + 1,
        };
        let region_pixels = self.region_pixels(frame.pixels());
        let failure = over.map(|over| {
            let runs = self.runs_over_the_flash_limit();
            let lenient = self.lenient_flash_failure(state.kind, area, runs, frame);
            let balanced = frame.balanced();
            let mut failure = found.failure(arrival.at, over, region_pixels, balanced, lenient);
            if state.kind == FlashKind::Red && frame.stage.counter.iso_reentered() {
                failure.red_transition = Some(super::RedTransition::NoCommonPair);
            }
            failure
        });
        // The area of the first synchronized reading that has one stands.
        let synchronized = state
            .cohorts
            .iter()
            .find_map(|&index| frame.red_cohorts[index].area);
        let Some(area) = synchronized else {
            return (failure, false);
        };
        let simultaneous = found.failure(
            arrival.at,
            area,
            region_pixels,
            None,
            LenientOutcome::of_frame(&self.evaluated, |readings| self.reads_red_under(readings)),
        );
        (Some(simultaneous.with_synchronized_area(failure)), true)
    }

    /// How many runs within the counting window put a pixel over the flash
    /// limit.
    pub(super) fn runs_over_the_flash_limit(&self) -> usize {
        runs_over(self.rule_set.luminance_flash.transition_limit())
    }

    fn only_small_bursts(&self, kind: FlashKind, frame: &CountedFrame<'_>) -> bool {
        self.small_bursts
            .as_ref()
            .is_some_and(|[luminance, red]| match kind {
                FlashKind::Luminance => luminance.covers(frame.counted.arrival.window_from),
                FlashKind::Red => red.covers(frame.counted.arrival.window_from),
            })
    }

    /// The largest run count from 1 to `cap` that enough pixels support at
    /// `frame`, or 0 when they support none: a count is supported when
    /// [`Self::measure`] accepts the pixels with at least that many runs of
    /// `kind`. `supported_at_cap` says whether `cap` is supported, where
    /// that is known. A supported cap ends the search, and a cap that is not
    /// supported bounds the search below it.
    fn largest_count(
        &self,
        kind: FlashKind,
        cap: u32,
        supported_at_cap: Option<bool>,
        frame: &mut CountedFrame<'_>,
    ) -> u32 {
        let (mut low, mut high) = match supported_at_cap {
            Some(true) => (cap, cap),
            Some(false) => (0, cap - 1),
            None => (0, cap),
        };
        if low < high && self.only_small_bursts(kind, frame) {
            return 0;
        }
        let flash = &self.rule_set.luminance_flash;
        let area_test = flash.area_test();
        while low < high {
            let middle = low + (high - low).div_ceil(2);
            let runs = usize::try_from(middle).expect("a count fits in usize");
            let supported = if let Some(pixels) = frame.active_pixels(runs) {
                match (area_test, self.window) {
                    (AreaTest::EachTransition, _) => pixels > 0,
                    (AreaTest::FlashArea, None) => flash.area.is_exceeded(pixels, frame.pixels()),
                    (AreaTest::FlashArea, Some(window)) => {
                        flash.area.is_exceeded(pixels, window.field_pixels())
                            && frame.any_window_exceeds(
                                runs,
                                RunReadings::default(),
                                window,
                                None,
                                |count| {
                                    flash
                                        .area
                                        .is_exceeded(u64::from(count), window.field_pixels())
                                },
                            )
                    }
                }
            } else {
                let area = frame.area_with(runs);
                (area.bounds.is_some() || (self.window.is_some() && area.pixels > 0))
                    && self.over_under(area, RunReadings::default(), runs, frame)
            };
            if supported {
                low = middle;
            } else {
                high = middle - 1;
            }
        }
        low
    }

    /// Takes `frame`, which the stage of the kind of flash at `kinds[kind_index]` counted, into
    /// that kind's warning for extended flashing.
    fn track_extended_flashing(&mut self, kind_index: usize, frame: &mut CountedFrame<'_>) {
        let Some(rule) = self.extended[kind_index]
            .as_ref()
            .map(ExtendedFlashingState::rule)
        else {
            return;
        };
        let near = self.near_the_limit(self.kinds[kind_index].kind, rule, frame);
        if let Some(extended) = &mut self.extended[kind_index] {
            extended.track(frame.counted.arrival.at, near, frame.is_reported());
        }
    }

    /// The flash area of `frame` when it is near the limit of `rule` for flashes of `kind`: the
    /// pixels with the rule's runs, when they are over the area limit or the pixels over the
    /// count limit are over the rule's share of the region. A warning rests on no lenient
    /// reading.
    fn near_the_limit(
        &self,
        kind: FlashKind,
        rule: ExtendedFlashing,
        frame: &mut CountedFrame<'_>,
    ) -> Option<Near> {
        // The same limits `luminance_limits_asked` and `red_limits_asked` give the counter, so
        // the ring read is the one asked for.
        let runs = runs_over(rule.near_limit());
        let flash = &self.rule_set.luminance_flash;
        let region_pixels = self.region_pixels(frame.pixels());
        if let Some(pixels) = frame.active_pixels(runs)
            && (pixels == 0
                || (flash.area_test() == AreaTest::FlashArea
                    && !rule.may_be_near(&flash.area, pixels, region_pixels)))
        {
            return None;
        }
        let area = frame.area_with(runs);
        if let Some(over) = self.measure(kind, area, runs, frame) {
            return Some(Near {
                area_pixels: over.area_pixels,
                bounds: over.bounds,
            });
        }
        let fail_runs = self.runs_over_the_flash_limit();
        let over_pixels = frame
            .active_pixels(fail_runs)
            .unwrap_or_else(|| frame.area_with(fail_runs).pixels);
        if !rule
            .over_the_count_limit
            .is_exceeded(over_pixels, region_pixels)
        {
            return None;
        }
        area.bounds.map(|bounds| Near {
            area_pixels: area.pixels,
            bounds,
        })
    }
}

/// The limits above its flash limit that `rule_set` asks the rings of its
/// luminance transitions about: the higher limit of a relaxed tier, and the
/// most runs a pixel may see without being near the limit for extended
/// flashing.
/// A limit of 0 asks nothing.
pub(super) fn luminance_limits_asked(rule_set: &RuleSet) -> [u32; 2] {
    let flash_limit = rule_set.luminance_flash.transition_limit();
    let tier = rule_set
        .relaxed_tier
        .map_or(0, |tier| tier.transition_limit());
    let extended = rule_set
        .extended_flashing
        .map_or(0, ExtendedFlashing::near_limit);
    [flash_limit.max(tier), extended]
}

/// The limits that `rule_set` asks the rings of its red transitions about: its flash limit, and
/// the most runs a pixel may see without being near the limit for extended flashing.
/// A limit of 0 asks nothing.
pub(super) fn red_limits_asked(rule_set: &RuleSet) -> [u32; 2] {
    let extended = rule_set
        .extended_flashing
        .map_or(0, ExtendedFlashing::near_limit);
    [rule_set.luminance_flash.transition_limit(), extended]
}

/// The lenient readings of `readings` that change which pixels are over a
/// limit, apart from the allowance for leading edges in frames of the video.
fn run_readings(readings: Readings) -> RunReadings {
    RunReadings {
        direction_never_expires: readings.contains(LenientReading::DirectionNeverExpires),
        leading_edges_apart: readings.contains(LenientReading::LeadingEdgesApart {
            apart: Interval::milliseconds(0),
        }),
    }
}

/// How many runs within the counting window bring a pixel up to
/// `transition_limit`, at least one.
pub(super) fn runs_at(transition_limit: u32) -> usize {
    runs_over(transition_limit).saturating_sub(1).max(1)
}

/// The count of a search that went up to `cap`.
fn stopped_at(count: u32, cap: u32) -> CountFound {
    CountFound {
        count,
        lower_bound: count == cap,
    }
}

/// How many runs within the counting window put a pixel over
/// `transition_limit`.
pub(super) fn runs_over(transition_limit: u32) -> usize {
    usize::try_from(transition_limit).expect("a count fits in usize") + 1
}

/// The pixels of a frame of this size.
pub(super) fn frame_pixels(frame: FrameSize) -> u64 {
    u64::try_from(frame.width).expect("a width fits in 64 bits")
        * u64::try_from(frame.height).expect("a height fits in 64 bits")
}

/// Whether a rule set links the red changes of the stage `red_detection`.
pub(super) fn links_moving_red(rules: &[RuleState], red_detection: usize) -> bool {
    rules
        .iter()
        .any(|rule| rule.moving_counts[1].is_some() && rule.red_detection == red_detection)
}

/// The parts of a frame that a rule set found, with the stage it read them in.
type EarlierParts = ((FlashKind, usize), Finder, Vec<Part>);

/// The stages that the flashes that move are read from.
struct MovingStages<'a> {
    detections: &'a mut [DetectionStage],
    red_detections: &'a mut [RedDetectionStage],
    photometries: &'a [PhotometryStage],
    bands: &'a Bands,
    size: [usize; 2],
}

impl MovingStages<'_> {
    /// The parts of frame `number` that `finder` takes from a stage. `earlier`
    /// holds those that the rule sets before it found in this frame.
    fn parts(
        self,
        stage: (FlashKind, usize),
        finder: Finder,
        number: FrameNumber,
        earlier: &mut Vec<EarlierParts>,
    ) -> Vec<Part> {
        let (kind, index) = stage;
        let shared = earlier
            .iter()
            .find(|&&(of, other, _)| of == stage && finder.finds_as(other));
        let mut parts = if let Some((_, _, parts)) = shared {
            parts.clone()
        } else {
            let parts = match kind {
                FlashKind::Luminance => {
                    self.detections[index].moving_parts(finder, number, self.size, self.bands)
                }
                FlashKind::Red => {
                    self.red_detections[index].moving_parts(finder, number, self.size, self.bands)
                }
            };
            earlier.push((stage, finder, parts.clone()));
            parts
        };
        // The rule sets that share parts can differ in what is too strong.
        if kind == FlashKind::Luminance
            && !parts.is_empty()
            && let Some(limit) = finder.strength()
        {
            let detection = &self.detections[index];
            let light = self.photometries[detection.photometry].luminance.now();
            let [width, height] = self.size;
            finder.mark_strong(
                &mut parts,
                &detection.strong_cells(light, width, height, limit),
            );
        }
        parts
    }
}

impl Analyzer {
    /// Links the luminance changes and the red changes of the newest frame to
    /// those before them, for every rule set, see
    /// [`crate::flash::moving_count`]. The red changes of the frame must be in
    /// [`super::tier::RedHistory`] by then.
    pub(super) fn count_moving_flashes(&mut self, number: FrameNumber, at: FrameTime) {
        let frame_pixels = frame_pixels(self.frame);
        let mut earlier = Vec::new();
        for rule in &mut self.rules {
            for moving in rule.moving_counts.iter_mut().flatten() {
                let now = Moment {
                    number,
                    pts: at.timestamp.pts,
                    window_from: self.clock.oldest_within(COUNTING_WINDOW, Edge::Outside),
                    merge_from: moving
                        .merge_interval
                        .map_or(number, |span| self.clock.oldest_within(span, Edge::Inside)),
                };
                let parts = match moving.found.take() {
                    Some((of, parts)) if of == number => parts,
                    _ => {
                        let stage = match moving.kind {
                            FlashKind::Luminance => detection_for(&self.detections, rule.detection),
                            FlashKind::Red => rule.red_detection,
                        };
                        MovingStages {
                            detections: &mut self.detections,
                            red_detections: &mut self.red_detections,
                            photometries: &self.photometries,
                            bands: &self.bands,
                            size: [self.frame.width, self.frame.height],
                        }
                        .parts(
                            (moving.kind, stage),
                            moving.flashes.finder(),
                            number,
                            &mut earlier,
                        )
                    }
                };
                let found = moving.flashes.record(parts, now);
                let broken = match &mut moving.tier {
                    None => found.map(|area| (area, moving.flashes.transitions_that_break_it())),
                    Some(tier) => tier.judge(
                        found,
                        rule.rule_set.luminance_flash.transition_limit(),
                        &moving.flashes,
                        &self.tier_red,
                        &self.clock,
                        Judged {
                            at,
                            number,
                            window_from: now.window_from,
                            frame_pixels,
                            balanced: None,
                        },
                        self.gate,
                    ),
                };
                let failure = broken.map(|(area, transitions)| {
                    Found {
                        kind: moving.kind,
                        clause: moving.clause,
                        limit: Limit::MovingFlashes,
                        transitions,
                    }
                    .failure(
                        at,
                        OverTheLimit {
                            area_pixels: area.pixels,
                            bounds: area.bounds,
                            window: area.window,
                        },
                        rule.window.map_or(frame_pixels, Window::field_pixels),
                        None,
                        LenientOutcome {
                            rests_on: Readings::NONE.with(LenientReading::EachPixelAlone),
                            removed_together: true,
                        },
                    )
                });
                let failure = self.gate.pass(failure);
                moving.spans.track(failure);
                if let Some(open) = &mut moving.spans.open {
                    // The lowest limit that any frame of the span breaks. Every
                    // frame of it breaks that one.
                    if let Some(failure) = failure {
                        open.failure.transitions =
                            open.failure.transitions.min(failure.transitions);
                    }
                    open.moving = union(open.moving, moving.flashes.reach());
                }
            }
        }
    }

    /// Counts the scene changes of frame `number`, shown at `at`, and opens,
    /// extends or closes the failures for them, for every rule set that
    /// limits scene changes.
    pub(super) fn track_scene_changes(&mut self, number: FrameNumber, at: FrameTime) {
        let newest = Judged {
            at,
            number,
            window_from: self.clock.oldest_within(COUNTING_WINDOW, Edge::Outside),
            frame_pixels: frame_pixels(self.frame),
            // A scene change is no flash area whose transitions could balance.
            balanced: None,
        };
        let whole_frame = Bounds {
            left: 0,
            top: 0,
            right: self.format.width,
            bottom: self.format.height,
        };
        for rule in &mut self.rules {
            let Some(scene) = &mut rule.scene else {
                continue;
            };
            let turns = scene.strong_turns(
                number,
                newest.frame_pixels,
                &self.detections,
                &self.photometries,
                &self.bands,
            );
            let detection = &self.detections[detection_for(&self.detections, scene.detection)];
            // A frame without a transition is no scene change.
            let counts = if !detection.any_transition {
                (0, 0)
            } else if let Some((fused_frame, rising, falling)) = scene.fused_counts
                && fused_frame == number
            {
                (rising, falling)
            } else {
                scene.changes.count_frame(
                    &detection.transitions,
                    detection.band_any_slice(),
                    &detection.origins,
                    self.photometries[detection.photometry].luminance.now(),
                    &self.bands,
                )
            };
            let taking_part = scene.changes.record(
                counts,
                turns,
                newest.frame_pixels,
                number,
                [
                    self.clock.oldest_within(detection.lookback, Edge::Inside),
                    newest.window_from,
                ],
            );
            let found = Found {
                kind: FlashKind::Luminance,
                clause: scene.rule.clause,
                limit: Limit::SceneChanges,
                transitions: scene.rule.run_limit + 1,
            };
            let area = scene.track_area(newest.window_from, taking_part);
            let lenient = |pixels| {
                let lenient = LenientOutcome::of_frame(&rule.evaluated, |readings| {
                    scene.changes.are_over_the_limit_under(
                        newest.window_from,
                        run_readings(readings),
                        readings.contains(LenientReading::SlowInversionsLeftOut),
                    )
                });
                newest.failure(found, pixels, whole_frame, lenient)
            };
            scene.spans.track(self.gate.pass(area.map(lenient)));
            let count = if self.gate.reports(at) {
                scene.changes.count(newest.window_from)
            } else {
                0
            };
            scene.counts.track(
                CountKind::SceneChange,
                at.timestamp,
                count,
                scene.rule.run_limit + 1,
            );
        }
    }
}
