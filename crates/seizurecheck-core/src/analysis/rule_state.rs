//! The state of one rule set: the failures and warnings it has found so far, the steps it
//! takes for each frame a counting stage has counted, and the scene changes it tracks.

use crate::flash::admission::FrameSize;
use crate::flash::clock::{Edge, FrameNumber};
use crate::flash::concurrent::SmallBursts;
use crate::flash::counting::{Bounds, FlashArea, RunReadings};
use crate::flash::extended::{ExtendedFlashingState, Near};
use crate::flash::scene::SceneChanges;
use crate::pattern::PatternRuleState;
use crate::photometry::{PhotometricModel, RedTest};
use crate::rule_set::{
    AreaTest, COUNTING_WINDOW, ExtendedFlashing, FlashKind, LenientReading, Numbers, Readings,
    RuleSet, RuleSetId, SceneChangeRule,
};
use crate::viewing_condition::Window;

use super::Analyzer;
use super::counting::{Counted, CountedFrame};
use super::result::{CountKind, CountStretch, Failure, FrameTime, LenientOutcome, Limit};
use super::spans::{Counts, Found, Judged, OverTheLimit, Spans};
use super::stages::{PhotometryStage, detection_for};
use super::tier::TierState;

/// One kind of flash under one rule set, with the failures found so far.
#[derive(Debug)]
pub(super) struct KindState {
    pub(super) kind: FlashKind,
    /// The clause a failure of this kind breaks.
    clause: &'static str,
    /// The index of the counting stage it reads.
    pub(super) counting: usize,
    pub(super) spans: Spans,
    counts: Counts,
    /// Indexes of the independent synchronized red readings selected.
    pub(super) cohorts: Vec<usize>,
}

impl KindState {
    pub(super) fn new(kind: FlashKind, clause: &'static str, counting: usize) -> Self {
        Self {
            kind,
            clause,
            counting,
            cohorts: Vec::new(),
            spans: Spans::default(),
            counts: Counts::default(),
        }
    }
}

/// The scene changes of one rule set, with the failures found so far.
#[derive(Debug)]
pub(super) struct SceneState {
    pub(super) rule: SceneChangeRule,
    /// The index of the detection stage of the transitions it counts.
    pub(super) detection: usize,
    pub(super) changes: SceneChanges,
    pub(super) spans: Spans,
    pub(super) counts: Counts,
    /// The most pixels of one scene change since the count last went over
    /// the limit, 0 while it is not over.
    pub(super) largest: u64,
    /// Pre-accumulated `(frame, rising, falling)` counts computed inside `measure_and_detect_fused`.
    pub(super) fused_counts: Option<(FrameNumber, u64, u64)>,
}

impl SceneState {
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
    /// Its pattern rule with what was found, when the text has one.
    pub(super) pattern: Option<PatternRuleState>,
    /// Its warning for extended flashing, when the text names it.
    pub(super) extended: Option<ExtendedFlashingState>,
    /// The lenient readings it evaluates, each once, see
    /// `docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md`.
    pub(super) evaluated: Vec<LenientReading>,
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
        self.window.map_or(frame_pixels, Window::pixels)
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
        let mut area_under = None;
        LenientOutcome::of_frame(&self.evaluated, |readings| {
            if kind == FlashKind::Red && !self.reads_red_under(readings) {
                return false;
            }
            let pixels = run_readings(readings);
            if pixels == RunReadings::default() {
                return true;
            }
            let detailed = *area_under.get_or_insert_with(|| frame.area_under_readings(runs));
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
    fn reads_red_under(&self, readings: Readings) -> bool {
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
                if !flash.area.is_exceeded(kept, window.pixels()) {
                    return false;
                }
                frame.any_window_exceeds(
                    runs,
                    pixels,
                    window,
                    area.bounds.map(|b| (kept, b)),
                    |count| flash.area.is_exceeded(u64::from(count), window.pixels()),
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
        let bounds = area.bounds?;
        if self.only_small_bursts(kind, frame) {
            return None;
        }
        let whole_area = OverTheLimit {
            area_pixels: area.pixels,
            bounds,
            window: None,
        };
        match (flash.area_test(), self.window) {
            // Every counted transition has passed the area limit already.
            (AreaTest::EachTransition, _) => Some(whole_area),
            (AreaTest::FlashArea, None) => flash
                .area
                .is_exceeded(area.pixels, frame.pixels())
                .then_some(whole_area),
            (AreaTest::FlashArea, Some(window)) => {
                // Where the whole flash area is within the limit, no window
                // holds more of it.
                if !flash.area.is_exceeded(area.pixels, window.pixels()) {
                    return None;
                }
                let (pixels, place) = frame.densest_window_if_exceeds(
                    runs,
                    RunReadings::default(),
                    window,
                    Some((area.pixels, bounds)),
                    |count| flash.area.is_exceeded(u64::from(count), window.pixels()),
                )?;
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

    /// Exact equivalent of [`Self::take_counted`] for an intermediate frame of a
    /// band-persistent batch where `window.is_none()`, `tier.is_none()`, `small_bursts.is_none()`,
    /// and every stage's fail-place active count is proven `<= area limit`.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "batch frame metadata, counting stage, precomputed near area, cohorts and gate"
    )]
    pub(super) fn take_counted_batch_intermediate(
        &mut self,
        counting_idx: usize,
        stage: &super::counting::CountingStage,
        at: FrameTime,
        frame_pixels: u64,
        near_area: Option<FlashArea>,
        red_cohorts: &[super::red_cohorts::Cohorts],
        gate: super::Gate,
    ) {
        let reported = gate.reports(at);
        let judges_luminance = self.judges(FlashKind::Luminance);
        let reads = |state: &KindState| {
            state.counting == counting_idx
                && (judges_luminance || state.kind != FlashKind::Luminance)
        };
        let counts_luminance = self
            .kinds
            .iter()
            .any(|state| state.kind == FlashKind::Luminance && reads(state));
        if counts_luminance && let Some(extended) = &mut self.extended {
            let runs = runs_over(extended.near_limit());
            let flash = &self.rule_set.luminance_flash;
            let active = stage
                .counter
                .hist_total_at(runs - 1)
                .expect("batch requires valid histogram");
            let near = if flash.area.is_exceeded(active, frame_pixels) {
                let area =
                    near_area.expect("batch precomputed near area when active exceeds limit");
                area.bounds.map(|bounds| Near {
                    area_pixels: area.pixels,
                    bounds,
                })
            } else {
                None
            };
            extended.track(at, near, reported);
        }
        let flash = &self.rule_set.luminance_flash;
        let region_pixels = self.region_pixels(frame_pixels);
        for kind_index in 0..self.kinds.len() {
            if !reads(&self.kinds[kind_index]) {
                continue;
            }
            let kind_state = &self.kinds[kind_index];
            let (count_kind, cap) = match kind_state.kind {
                FlashKind::Luminance => (
                    CountKind::Luminance,
                    luminance_limits_asked(&self.rule_set)[0] + 1,
                ),
                FlashKind::Red => (
                    CountKind::Red,
                    self.rule_set.luminance_flash.transition_limit() + 1,
                ),
            };
            let count = if reported {
                let mut low = 0_u32;
                let mut high = if cap == stage.transition_limit + 1 {
                    cap - 1
                } else {
                    cap
                };
                while low < high {
                    let middle = low + (high - low).div_ceil(2);
                    let runs = usize::try_from(middle).expect("a count fits in usize");
                    let pixels = stage
                        .counter
                        .hist_total_at(runs - 1)
                        .expect("batch requires valid histogram");
                    if flash.area.is_exceeded(pixels, frame_pixels) {
                        low = middle;
                    } else {
                        high = middle - 1;
                    }
                }
                kind_state
                    .cohorts
                    .iter()
                    .map(|&index| red_cohorts[index].count)
                    .fold(low, u32::max)
            } else {
                0
            };
            self.kinds[kind_index]
                .counts
                .track(count_kind, at.timestamp, count, cap);

            let kind_state = &self.kinds[kind_index];
            let synchronized = kind_state
                .cohorts
                .iter()
                .find_map(|&index| red_cohorts[index].area);
            let failure = synchronized.and_then(|area| {
                let found = Found {
                    kind: kind_state.kind,
                    clause: kind_state.clause,
                    limit: Limit::Flashes,
                    transitions: self.rule_set.luminance_flash.transition_limit() + 1,
                };
                let simultaneous = found.failure(
                    at,
                    area,
                    region_pixels,
                    None,
                    LenientOutcome::of_frame(&self.evaluated, |readings| {
                        self.reads_red_under(readings)
                    }),
                );
                gate.pass(Some(simultaneous))
            });
            self.kinds[kind_index].spans.track(failure);
        }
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
        let counts_luminance = self
            .kinds
            .iter()
            .any(|state| state.kind == FlashKind::Luminance && reads(state));
        if counts_luminance {
            self.track_extended_flashing(frame);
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
        let tiered = kind == FlashKind::Luminance && self.tier.is_some();
        let over = if tiered {
            None
        } else {
            let runs = self.runs_over_the_flash_limit();
            self.measure(kind, frame.counted.area, runs, frame)
        };
        self.track_count(kind_index, (!tiered).then_some(over.is_some()), frame);
        if let (FlashKind::Luminance, Some(tier)) = (kind, &mut self.tier) {
            tier.take_counted(&self.rule_set.luminance_flash, self.detection, frame);
            return;
        }
        self.track_flash_failure(kind_index, over, frame);
    }

    /// Takes the reported transition count of `frame` into the count
    /// timeline of the kind of flash at `kinds[kind_index]`: the largest run
    /// count that enough pixels support, up to the cap the rings can tell,
    /// and 0 at a frame the result does not report. `over_the_flash_limit`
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
        let (count_kind, cap) = match state.kind {
            FlashKind::Luminance => (
                CountKind::Luminance,
                luminance_limits_asked(&self.rule_set)[0] + 1,
            ),
            FlashKind::Red => (
                CountKind::Red,
                self.rule_set.luminance_flash.transition_limit() + 1,
            ),
        };
        let count = if frame.is_reported() {
            // This qualification belongs to this rule, kind and arrival,
            // including its area limit and window. Reuse it only at the run
            // count the stage measured. NHK's luminance cap is eleven, not
            // the ordinary seven.
            let supported_at_cap =
                over_the_flash_limit.filter(|_| cap == frame.stage.transition_limit + 1);
            let count = self.largest_count(state.kind, cap, supported_at_cap, frame);
            // The largest count of the synchronized readings stands.
            state
                .cohorts
                .iter()
                .map(|&index| frame.red_cohorts[index].count)
                .fold(count, u32::max)
        } else {
            0
        };
        self.kinds[kind_index].counts.track(
            count_kind,
            frame.counted.arrival.at.timestamp,
            count,
            cap,
        );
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
        let mut failure = frame.gate.pass(self.flash_failure(kind_index, over, frame));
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
    fn flash_failure(
        &self,
        kind_index: usize,
        over: Option<OverTheLimit>,
        frame: &mut CountedFrame<'_>,
    ) -> Option<Failure> {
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
            found.failure(arrival.at, over, region_pixels, balanced, lenient)
        });
        // The area of the first synchronized reading that has one stands.
        let synchronized = state
            .cohorts
            .iter()
            .find_map(|&index| frame.red_cohorts[index].area);
        let Some(area) = synchronized else {
            return failure;
        };
        let simultaneous = found.failure(
            arrival.at,
            area,
            region_pixels,
            None,
            LenientOutcome::of_frame(&self.evaluated, |readings| self.reads_red_under(readings)),
        );
        Some(simultaneous.with_synchronized_area(failure))
    }

    /// How many runs within the counting window put a pixel over the flash
    /// limit.
    fn runs_over_the_flash_limit(&self) -> usize {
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
                        flash.area.is_exceeded(pixels, window.pixels())
                            && frame.any_window_exceeds(
                                runs,
                                RunReadings::default(),
                                window,
                                None,
                                |count| flash.area.is_exceeded(u64::from(count), window.pixels()),
                            )
                    }
                }
            } else {
                let area = frame.area_with(runs);
                area.bounds.is_some() && self.over_under(area, RunReadings::default(), runs, frame)
            };
            if supported {
                low = middle;
            } else {
                high = middle - 1;
            }
        }
        low
    }

    /// Takes `frame`, which the stage of the luminance transitions counted,
    /// into the warning for extended flashing.
    fn track_extended_flashing(&mut self, frame: &mut CountedFrame<'_>) {
        // The same limit `luminance_limits_asked` gives the counter, so the ring read is the one
        // asked for.
        let Some(runs) = self
            .extended
            .as_ref()
            .map(|extended| runs_over(extended.near_limit()))
        else {
            return;
        };
        let flash = &self.rule_set.luminance_flash;
        let near = if let Some(pixels) = frame.active_pixels(runs)
            && (pixels == 0
                || (flash.area_test() == AreaTest::FlashArea
                    && !flash.area.is_exceeded(
                        pixels,
                        self.window.map_or_else(|| frame.pixels(), Window::pixels),
                    )))
        {
            None
        } else {
            // A warning rests on no lenient reading.
            let area = frame.area_with(runs);
            self.measure(FlashKind::Luminance, area, runs, frame)
                .map(|over| Near {
                    area_pixels: over.area_pixels,
                    bounds: over.bounds,
                })
        };
        if let Some(extended) = &mut self.extended {
            extended.track(frame.counted.arrival.at, near, frame.is_reported());
        }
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

/// The lenient readings of `readings` that change which pixels are over a
/// limit.
fn run_readings(readings: Readings) -> RunReadings {
    RunReadings {
        direction_never_expires: readings.contains(LenientReading::DirectionNeverExpires),
        leading_edges_apart: readings
            .contains(LenientReading::LeadingEdgesFramesApart { frames: 0 }),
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

impl Analyzer {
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
            let detection = &self.detections[detection_for(&self.detections, scene.detection)];
            let luminance = self.photometries[detection.photometry].luminance.now();
            // A frame without a transition is no scene change.
            let taking_part = if let Some((fused_frame, rising, falling)) = scene.fused_counts
                && fused_frame == number
            {
                detection.any_transition.then(|| {
                    scene.changes.record_counts(
                        rising,
                        falling,
                        newest.frame_pixels,
                        number,
                        newest.window_from,
                    )
                })
            } else {
                detection.any_transition.then(|| {
                    scene.changes.record(
                        &detection.transitions,
                        detection.band_any_slice(),
                        &detection.origins,
                        luminance,
                        newest.frame_pixels,
                        number,
                        newest.window_from,
                        &self.bands,
                    )
                })
            };
            let found = Found {
                kind: FlashKind::Luminance,
                clause: scene.rule.clause,
                limit: Limit::SceneChanges,
                transitions: scene.rule.run_limit + 1,
            };
            let area = scene.track_area(newest.window_from, taking_part.flatten());
            let lenient = |pixels| {
                let lenient = LenientOutcome::of_frame(&rule.evaluated, |readings| {
                    scene
                        .changes
                        .are_over_the_limit_under(newest.window_from, run_readings(readings))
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
