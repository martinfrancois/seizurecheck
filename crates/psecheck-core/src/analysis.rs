//! The analysis: frames in, one verdict per rule set out.
//!
//! An [`Analyzer`] takes the frames of one video in order and checks every
//! selected rule set in the same pass. Rule sets whose limits are equal share
//! the work: photometry runs once per photometric model, transition detection
//! once per critical difference or chromaticity distance, and counting once
//! per kind of flash, transition limit, merge rule and admission rule. Only
//! the area test and the failures are kept per rule set.
//! `docs/adr/0054-one-pass-core-with-rule-sets-as-data.md` in the repository
//! says why.
//!
//! A verdict covers what the rule sets hold today: luminance flashes and red
//! flashes on SDR content. Regular patterns are not checked yet, so a pass
//! here is not yet a pass against the whole standard.

// Every number here is compared with a limit of a standard.
#![deny(clippy::float_arithmetic)]

use core::fmt;

use crate::colour::Transfer;
use crate::conversion::rgb_row;
use crate::flash::admission::{FinePatternFilter, FrameSize, Scratch, SynchronyGate};
use crate::flash::clock::{Clock, ClockError, Edge, FrameNumber};
use crate::flash::counting::{Counter, FlashArea};
use crate::flash::detection::{Direction, detect};
use crate::flash::history::History;
use crate::flash::red::{self, RedPlanes};
use crate::frame::{Frame, FrameError, FrameFormat, Timestamp};
use crate::photometry::{Photometer, PhotometricModel};
use crate::rule_set::{
    Admission, AreaLimit, AreaTest, COUNTING_WINDOW, ChromaticityDistance, CriticalDifference,
    FlashKind, FlashRule, Interpretation, Interval, Region, ReliedOn, RuleSet, RuleSetId,
};
use crate::viewing_condition::ViewingCondition;

pub use crate::flash::counting::Bounds;
pub use crate::viewing_condition::Window;

/// What psecheck does not check yet, in words a report prints next to the verdicts.
/// A pass means the video stays within the limits the rule set checks today,
/// and these are not among them. Remove an entry in the change that starts
/// checking it.
pub const NOT_CHECKED_YET: &[&str] = &["regular patterns"];

/// A pass or a fail of one video against one rule set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The video stays within every limit the rule set checks.
    Pass,
    /// The video breaks a limit of the rule set.
    Fail,
}

/// A frame of the analysed video.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameTime {
    /// The frame's position in the video, from 0.
    pub frame: u64,
    /// When the frame is shown.
    pub timestamp: Timestamp,
}

/// One unbroken span of frames in which a rule set's limits are broken.
///
/// What a failure reports is decided in
/// `docs/adr/0066-a-failure-is-an-unbroken-span-of-frames-over-the-area-limit.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Failure {
    /// The kind of flash.
    pub kind: FlashKind,
    /// The clause of the standard that the video breaks.
    pub clause: &'static str,
    /// The first frame at which the flash area is over the area limit.
    pub start: FrameTime,
    /// The last frame of the span.
    pub end: FrameTime,
    /// The transitions within one second that every pixel of the flash area
    /// saw: one more than the rule allows. Counting stops there, because a
    /// verdict needs no more.
    pub transitions: u32,
    /// The largest flash area of the span, in pixels. Where the area limit
    /// is measured in a window, these are the pixels of the flash area
    /// inside the one window that holds the most of them.
    pub area_pixels: u64,
    /// The pixels of the region the area limit is a share of: the whole
    /// frame, or one window. A window can be larger than the frame, see
    /// [`RuleSetResult::window`]. Where the area limit applies to each
    /// transition, as under the Trace Center 2024 proposal, the flash area
    /// was not compared with it, and `area_pixels` can be any share of this
    /// number.
    pub region_pixels: u64,
    /// The smallest rectangle around the flash area of every frame of the
    /// span.
    pub bounds: Bounds,
    /// The window that held the most pixels of the flash area, at the frame
    /// with the largest `area_pixels`: the first such window in row order,
    /// clipped to the frame. `None` where the flash area is measured on the
    /// whole frame, and where the area limit applies to each transition.
    pub window: Option<Bounds>,
}

/// The result of one rule set.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct RuleSetResult {
    /// The rule set, with its limits, its analysis version and whether its
    /// verdicts are provisional.
    pub rule_set: RuleSet,
    /// Fail when there is any failure, else pass.
    pub verdict: Verdict,
    /// The failures in the order they began. Where a luminance flash and a
    /// red flash begin at the same frame, the luminance flash comes first.
    pub failures: Vec<Failure>,
    /// The photometric model the verdict measured the video with. The
    /// content's transfer function and the rule set's display for SDR video
    /// decide it.
    pub photometric_model: PhotometricModel,
    /// The interpretations this verdict relied on.
    pub interpretations: Vec<Interpretation>,
    /// The window the area limit was measured in, in pixels of the frame,
    /// under the viewing condition of the analysis. `None` for a rule set
    /// that measures the whole frame.
    pub window: Option<Window>,
}

/// What the analysis found, per rule set.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Analysis {
    /// The size, bit depth and colour description the video was measured
    /// with.
    pub format: FrameFormat,
    /// The number of frames analysed.
    pub frames: u64,
    /// The viewing condition the windows of the area limits were sized for.
    pub viewing_condition: ViewingCondition,
    /// One result per selected rule set, in the order they were selected.
    pub results: Vec<RuleSetResult>,
}

impl Analysis {
    /// The result of the rule set `id`, when it was selected.
    #[must_use]
    pub fn result(&self, id: RuleSetId) -> Option<&RuleSetResult> {
        self.results.iter().find(|result| result.rule_set.id == id)
    }
}

/// How many stages an analysis runs per frame. Rule sets with equal limits
/// share a stage, so the numbers say how much work the selection costs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Stages {
    /// Photometry runs once per photometric model.
    pub luminance: usize,
    /// Detection of luminance transitions runs once per photometric model,
    /// critical difference and lookback.
    pub detection: usize,
    /// Counting of luminance transitions runs once per detection stage,
    /// transition limit, merge interval and admission rule.
    pub counting: usize,
    /// Detection of red transitions runs once per photometric model,
    /// chromaticity distance and lookback.
    pub red_detection: usize,
    /// Counting of red transitions runs once per red detection stage,
    /// transition limit, merge interval and admission rule.
    pub red_counting: usize,
}

/// Why a video can't be analysed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum AnalysisError {
    /// The format has no pixels, or more than this platform can address.
    Format(FrameError),
    /// The format has 2^32 pixels or more, and a selected rule set measures
    /// windows, whose pixels are counted in 32 bits.
    TooManyPixels,
    /// A frame's size, bit depth, colour description or field order differs
    /// from the format the analysis was started with.
    FormatChanged {
        /// The position of the refused frame, from 0.
        frame: u64,
    },
    /// A frame's time base differs from the first frame's.
    TimeBaseChanged {
        /// The position of the refused frame, from 0.
        frame: u64,
    },
    /// A frame's timestamp is not after the timestamp of the frame before.
    TimestampNotIncreasing {
        /// The position of the refused frame, from 0.
        frame: u64,
    },
    /// The video has more frames than the analysis can number.
    TooManyFrames,
    /// No frame was given. A video without frames gets no verdict.
    NoFrames,
}

impl fmt::Display for AnalysisError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format(error) => write!(formatter, "the format can't be analysed: {error}"),
            Self::TooManyPixels => write!(
                formatter,
                "the frame has more than {} pixels, the most a rule set that measures windows can count",
                u32::MAX
            ),
            Self::FormatChanged { frame } => write!(
                formatter,
                "frame {frame} has another size, bit depth, colour description or field order than the video started with"
            ),
            Self::TimeBaseChanged { frame } => write!(
                formatter,
                "frame {frame} has another time base than the first frame"
            ),
            Self::TimestampNotIncreasing { frame } => write!(
                formatter,
                "the timestamp of frame {frame} is not after the timestamp of the frame before it"
            ),
            Self::TooManyFrames => write!(
                formatter,
                "the video has more than {} frames",
                crate::flash::clock::LAST_FRAME_NUMBER
            ),
            Self::NoFrames => formatter
                .write_str("the video has no frames, so there is nothing to give a verdict on"),
        }
    }
}

impl core::error::Error for AnalysisError {}

/// The luminance and the saturated-red flag of the newest frames under one
/// photometric model.
#[derive(Debug)]
struct PhotometryStage {
    model: PhotometricModel,
    photometer: Photometer,
    luminance: History<u32>,
    saturated_red: History<bool>,
}

impl PhotometryStage {
    /// Empties the newest frame, before the rows of the next one arrive.
    fn start_frame(&mut self) {
        self.luminance.start_frame();
        self.saturated_red.start_frame();
    }

    /// Adds the luminance and the saturated-red flag of one row of R'G'B'
    /// code values to the newest frame.
    fn measure_row(&mut self, row: &[[u16; 3]]) {
        for &rgb in row {
            let (luminance, saturated_red) = self.photometer.luminance_and_saturated_red(rgb);
            self.luminance.push(luminance);
            self.saturated_red.push(saturated_red);
        }
    }

    /// Files the newest frame as `number` and drops the frames older than
    /// `keep_from`.
    fn keep(&mut self, number: FrameNumber, keep_from: FrameNumber) {
        self.luminance.keep(number, keep_from);
        self.saturated_red.keep(number, keep_from);
    }
}

/// The luminance transitions of the newest frame for one critical
/// difference.
#[derive(Debug)]
struct DetectionStage {
    /// The index of the photometry stage it reads.
    photometry: usize,
    critical_difference: CriticalDifference,
    lookback: Interval,
    transitions: Vec<Option<Direction>>,
    /// Whether any pixel has a transition at the newest frame.
    any_transition: bool,
    /// Whether two consecutive frames were further apart than the lookback.
    gap_above_lookback: bool,
}

/// The red transitions of the newest frame for one chromaticity distance.
#[derive(Debug)]
struct RedDetectionStage {
    /// The index of the photometry stage it reads.
    photometry: usize,
    distance: ChromaticityDistance,
    lookback: Interval,
    transitions: Vec<Option<Direction>>,
    /// Whether any pixel has a transition at the newest frame.
    any_transition: bool,
    /// Whether any pixel changed between a saturated red and black.
    against_black: bool,
}

/// The detection stage a counting stage reads its transitions from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Detection {
    /// The index of a stage for luminance transitions.
    Luminance(usize),
    /// The index of a stage for red transitions.
    Red(usize),
}

/// The transitions a detection stage found at the newest frame.
#[derive(Clone, Copy, Debug)]
struct FrameTransitions<'a> {
    of_pixels: &'a [Option<Direction>],
    /// Whether any pixel has a transition.
    any: bool,
}

impl DetectionStage {
    fn frame_transitions(&self) -> FrameTransitions<'_> {
        FrameTransitions {
            of_pixels: &self.transitions,
            any: self.any_transition,
        }
    }
}

impl RedDetectionStage {
    fn frame_transitions(&self) -> FrameTransitions<'_> {
        FrameTransitions {
            of_pixels: &self.transitions,
            any: self.any_transition,
        }
    }
}

/// The frame a counting stage counts next, under an admission rule that
/// decides a frame as it arrives.
#[derive(Clone, Copy, Debug)]
struct Waiting {
    number: FrameNumber,
    arrival: Arrival,
    /// Whether the frame has a transition, which the stage's `admitted`
    /// then holds.
    has_transitions: bool,
}

/// What the counting stage needs to know about a frame. It travels with the
/// frame while the synchrony gate holds the frame back.
#[derive(Clone, Copy, Debug)]
struct Arrival {
    at: FrameTime,
    /// The oldest frame inside the counting window that ends at this frame.
    window_from: FrameNumber,
    /// The oldest frame within the merge interval before this frame, when
    /// the stage merges fast flashes.
    merge_from: Option<FrameNumber>,
}

/// An admission rule in pixels of the frame. Two rule sets share a counting
/// stage only when theirs are equal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AdmissionRule {
    All,
    FinePattern(FinePatternFilter),
    SynchronyGate {
        within: Interval,
        window: Window,
        limit: AreaLimit,
    },
}

impl AdmissionRule {
    /// The admission rule of `rule` for frames of `format` under
    /// `viewing_condition`.
    fn of(rule: &FlashRule, viewing_condition: ViewingCondition, format: &FrameFormat) -> Self {
        match rule.admission {
            Admission::All => Self::All,
            Admission::FinePattern(test) => {
                let pixels = |angle| {
                    viewing_condition.pixels_of_angle(
                        angle,
                        test.field_width_css_pixels,
                        format.width,
                        format.height,
                    )
                };
                // The smallest square that is not fine has the angle rounded
                // up to whole pixels. The balance box is rounded down and
                // holds at least two pixels a side, so that it can hold both
                // directions.
                let (_, block) = pixels(test.coarse_from);
                let (balance_box, _) = pixels(test.balance_box);
                Self::FinePattern(FinePatternFilter {
                    block,
                    balance_box: balance_box.max(2),
                    balance: test.balance,
                })
            }
            Admission::SynchronyGate(within) => Self::SynchronyGate {
                within,
                // On the whole frame the gate has one window, the frame.
                window: window_of(rule.area.region, viewing_condition, format).unwrap_or(Window {
                    width: format.width,
                    height: format.height,
                }),
                limit: rule.area,
            },
        }
    }

    /// The span of time the rule asks the clock about, when it has one.
    fn interval(self) -> Option<Interval> {
        match self {
            Self::All | Self::FinePattern(_) => None,
            Self::SynchronyGate { within, .. } => Some(within),
        }
    }
}

/// The window `region` stands for on frames of `format`, or `None` for the
/// whole frame.
fn window_of(
    region: Region,
    viewing_condition: ViewingCondition,
    format: &FrameFormat,
) -> Option<Window> {
    match region {
        Region::WholeFrame => None,
        Region::Window { width, height } => {
            Some(viewing_condition.window(width, height, format.width, format.height))
        }
    }
}

/// The state an admission rule keeps between frames.
#[derive(Debug)]
enum Admitter {
    All,
    FinePattern {
        filter: FinePatternFilter,
        /// Whether the filter dropped any transition so far.
        dropped: bool,
    },
    SynchronyGate(SynchronyGate<Arrival>),
}

/// The run rings for one kind of transition, transition limit, merge rule
/// and admission rule.
#[derive(Debug)]
struct CountingStage {
    detection: Detection,
    transition_limit: u32,
    merge_interval: Option<Interval>,
    admission: AdmissionRule,
    admitter: Admitter,
    /// The admitted transitions of the frame that is counted next.
    admitted: Vec<Option<Direction>>,
    /// The frame that is counted next, under an admission rule that decides
    /// a frame as it arrives.
    waiting: Option<Waiting>,
    counter: Counter,
}

impl CountingStage {
    /// Takes the transitions of the frame `number`. `synchronised_from` is
    /// the oldest frame within the synchrony interval before it, under an
    /// admission rule with such an interval.
    fn offer(
        &mut self,
        found: FrameTransitions<'_>,
        number: FrameNumber,
        arrival: Arrival,
        synchronised_from: Option<FrameNumber>,
        frame: FrameSize,
        scratch: &mut Scratch,
    ) {
        let waiting = Waiting {
            number,
            arrival,
            has_transitions: found.any,
        };
        match &mut self.admitter {
            Admitter::All => {
                if found.any {
                    self.admitted.clear();
                    self.admitted.extend_from_slice(found.of_pixels);
                }
                self.waiting = Some(waiting);
            }
            Admitter::FinePattern { filter, dropped } => {
                if found.any {
                    *dropped |= filter.admit(found.of_pixels, frame, scratch, &mut self.admitted);
                }
                self.waiting = Some(waiting);
            }
            Admitter::SynchronyGate(gate) => gate.push(
                number,
                synchronised_from.expect("the gate has a synchrony interval"),
                arrival,
                found.of_pixels,
            ),
        }
    }

    /// Counts the admitted transitions of the next frame whose admission is
    /// decided, and returns that frame with its flash area. The synchrony
    /// gate decides a frame when later frames have arrived, or when the
    /// video has `ended`.
    fn count_next(
        &mut self,
        ended: bool,
        frame: FrameSize,
        scratch: &mut Scratch,
    ) -> Option<(Arrival, FlashArea)> {
        let Waiting {
            number,
            arrival,
            has_transitions,
        } = match &mut self.admitter {
            Admitter::All | Admitter::FinePattern { .. } => self.waiting.take(),
            Admitter::SynchronyGate(gate) => gate
                .next_decided(ended, frame, scratch, &mut self.admitted)
                .map(|(number, arrival)| Waiting {
                    number,
                    arrival,
                    has_transitions: true,
                }),
        }?;
        // A frame without a transition changes no run.
        if has_transitions {
            self.counter
                .record(&self.admitted, number, arrival.merge_from);
        }
        Some((arrival, self.counter.flash_area(arrival.window_from)))
    }

    /// Whether the admission rule dropped a transition as part of a fine,
    /// balanced pattern.
    fn dropped_a_fine_pattern(&self) -> bool {
        matches!(self.admitter, Admitter::FinePattern { dropped: true, .. })
    }
}

/// One kind of flash under one rule set, with the failures found so far.
#[derive(Debug)]
struct KindState {
    kind: FlashKind,
    /// The clause a failure of this kind breaks.
    clause: &'static str,
    /// The index of the counting stage it reads.
    counting: usize,
    /// The failure that includes the newest counted frame.
    open: Option<Failure>,
    failures: Vec<Failure>,
}

impl KindState {
    fn new(kind: FlashKind, clause: &'static str, counting: usize) -> Self {
        Self {
            kind,
            clause,
            counting,
            open: None,
            failures: Vec::new(),
        }
    }

    /// Opens, extends or closes the failure with what the frame at `at`
    /// shows. A failure that opens reports `transitions` and
    /// `region_pixels`.
    fn track(
        &mut self,
        found: Option<OverTheLimit>,
        at: FrameTime,
        transitions: u32,
        region_pixels: u64,
    ) {
        let Some(found) = found else {
            self.failures.extend(self.open.take());
            return;
        };
        if let Some(failure) = &mut self.open {
            failure.end = at;
            failure.bounds = failure.bounds.union(found.bounds);
            if found.area_pixels > failure.area_pixels {
                failure.area_pixels = found.area_pixels;
                failure.window = found.window;
            }
        } else {
            self.open = Some(Failure {
                kind: self.kind,
                clause: self.clause,
                start: at,
                end: at,
                transitions,
                area_pixels: found.area_pixels,
                region_pixels,
                bounds: found.bounds,
                window: found.window,
            });
        }
    }
}

/// One rule set with what was found so far.
#[derive(Debug)]
struct RuleState {
    rule_set: RuleSet,
    /// The photometric model its verdict is measured with.
    photometric_model: PhotometricModel,
    /// The index of the detection stage of its luminance transitions.
    detection: usize,
    /// The index of the detection stage of its red transitions.
    red_detection: usize,
    /// The window its area limit is measured in, or `None` for the whole
    /// frame.
    window: Option<Window>,
    /// Luminance flashes, then red flashes: the order of two failures that
    /// begin at the same frame.
    kinds: [KindState; 2],
}

/// A flash area that breaks a rule set's limits at one frame.
#[derive(Clone, Copy, Debug)]
struct OverTheLimit {
    area_pixels: u64,
    bounds: Bounds,
    window: Option<Bounds>,
}

impl RuleState {
    /// The pixels of the region the area limit is a share of.
    fn region_pixels(&self, frame_pixels: u64) -> u64 {
        self.window.map_or(frame_pixels, Window::pixels)
    }

    /// Whether the flash area `area` of a frame breaks the limits, and with
    /// how many pixels. `counter` holds the counts the area was taken from.
    fn measure(
        &self,
        area: FlashArea,
        counter: &Counter,
        arrival: &Arrival,
        frame: FrameSize,
        scratch: &mut Scratch,
    ) -> Option<OverTheLimit> {
        // A red flash has the area limit of the luminance flash.
        let flash = &self.rule_set.luminance_flash;
        let bounds = area.bounds?;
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
                .is_exceeded(area.pixels, frame_pixels(frame))
                .then_some(whole_area),
            (AreaTest::FlashArea, Some(window)) => {
                // Where the whole flash area is within the limit, no window
                // holds more of it.
                if !flash.area.is_exceeded(area.pixels, window.pixels()) {
                    return None;
                }
                let set = &mut scratch.set;
                set.fill(
                    frame.width,
                    frame.height,
                    counter.over_the_limit(arrival.window_from),
                );
                let (pixels, place) = set.densest_window(window.width, window.height);
                flash
                    .area
                    .is_exceeded(u64::from(pixels), window.pixels())
                    .then_some(OverTheLimit {
                        area_pixels: u64::from(pixels),
                        bounds,
                        window: Some(place),
                    })
            }
        }
    }
}

/// The pixels of a frame of this size.
fn frame_pixels(frame: FrameSize) -> u64 {
    u64::try_from(frame.width).expect("a width fits in 64 bits")
        * u64::try_from(frame.height).expect("a height fits in 64 bits")
}

/// Checks the frames of one video against the selected rule sets.
#[derive(Debug)]
pub struct Analyzer {
    format: FrameFormat,
    frame: FrameSize,
    viewing_condition: ViewingCondition,
    clock: Clock,
    frames: u64,
    /// The R'G'B' code values of the newest frames. A red transition reads
    /// the chromaticity of a pixel from them, and only for a pixel whose
    /// saturated-red flag changed, see
    /// `docs/adr/0067-red-detection-keeps-code-values-and-measures-chromaticity-on-demand.md`.
    code_values: History<[u16; 3]>,
    photometries: Vec<PhotometryStage>,
    detections: Vec<DetectionStage>,
    red_detections: Vec<RedDetectionStage>,
    countings: Vec<CountingStage>,
    rules: Vec<RuleState>,
    row: Vec<[u16; 3]>,
    scratch: Scratch,
}

impl Analyzer {
    /// Sets up the analysis of a video whose frames all have `format`, seen
    /// under `viewing_condition`. An empty selection of rule sets is
    /// analysed too and gives no result.
    ///
    /// The viewing condition sizes the windows of the rule sets that limit
    /// flashes to a share of the viewer's field of view. The other rule sets
    /// do not depend on it.
    ///
    /// # Errors
    ///
    /// [`AnalysisError::Format`] when the format has no pixels or more than
    /// the platform can address. [`AnalysisError::TooManyPixels`] when it
    /// has 2^32 pixels or more and a selected rule set measures windows.
    pub fn new(
        rule_sets: &[RuleSet],
        viewing_condition: ViewingCondition,
        format: FrameFormat,
    ) -> Result<Self, AnalysisError> {
        let frame = frame_size(&format).map_err(AnalysisError::Format)?;
        // The windows are counted in 32 bits. This is checked before any
        // stage reserves memory for the frame.
        if rule_sets.iter().any(measures_windows) && u32::try_from(frame_pixels(frame)).is_err() {
            return Err(AnalysisError::TooManyPixels);
        }
        let pixels = frame.width * frame.height;
        let mut analyzer = Self {
            format,
            frame,
            viewing_condition,
            clock: Clock::new(longest_interval(rule_sets)),
            frames: 0,
            code_values: History::new(pixels),
            photometries: Vec::new(),
            detections: Vec::new(),
            red_detections: Vec::new(),
            countings: Vec::new(),
            rules: Vec::new(),
            row: Vec::new(),
            scratch: Scratch::default(),
        };
        for rule_set in rule_sets {
            let transfer = format.colour.transfer;
            let model = PhotometricModel::for_content(transfer, rule_set.sdr_video_display);
            let photometry = analyzer.photometry_stage(model, pixels);
            // A red flash is counted within the limits of the luminance
            // flash, see
            // docs/adr/0068-a-red-flash-rule-holds-what-differs-from-the-luminance-rule.md
            let rule = &rule_set.luminance_flash;
            let red_rule = &rule_set.red_flash;
            let detection = analyzer.detection_stage(
                photometry,
                rule.critical_difference_for(transfer),
                rule.lookback,
            );
            let red_detection = analyzer.red_detection_stage(
                photometry,
                red_rule.chromaticity_distance,
                rule.lookback,
            );
            let admission = AdmissionRule::of(rule, viewing_condition, &format);
            let kinds = [
                (
                    FlashKind::Luminance,
                    rule.clause,
                    Detection::Luminance(detection),
                ),
                (
                    FlashKind::Red,
                    red_rule.clause,
                    Detection::Red(red_detection),
                ),
            ]
            .map(|(kind, clause, detection)| {
                let counting = analyzer.counting_stage(detection, rule, admission, pixels);
                KindState::new(kind, clause, counting)
            });
            analyzer.rules.push(RuleState {
                rule_set: *rule_set,
                photometric_model: model,
                detection,
                red_detection,
                window: window_of(rule.area.region, viewing_condition, &format),
                kinds,
            });
        }
        Ok(analyzer)
    }

    /// The index of the photometry stage for `model`, added when no rule set
    /// before asked for it.
    fn photometry_stage(&mut self, model: PhotometricModel, pixels: usize) -> usize {
        if let Some(index) = self
            .photometries
            .iter()
            .position(|stage| stage.model == model)
        {
            return index;
        }
        let colour = &self.format.colour;
        self.photometries.push(PhotometryStage {
            model,
            photometer: Photometer::new(
                model,
                self.format.bit_depth,
                colour.range,
                colour.primaries,
            ),
            luminance: History::new(pixels),
            saturated_red: History::new(pixels),
        });
        self.photometries.len() - 1
    }

    /// The index of the detection stage for luminance transitions with these
    /// parameters, added when no rule set before asked for it.
    fn detection_stage(
        &mut self,
        photometry: usize,
        critical_difference: CriticalDifference,
        lookback: Interval,
    ) -> usize {
        if let Some(index) = self.detections.iter().position(|stage| {
            stage.photometry == photometry
                && stage.critical_difference == critical_difference
                && stage.lookback == lookback
        }) {
            return index;
        }
        self.detections.push(DetectionStage {
            photometry,
            critical_difference,
            lookback,
            transitions: Vec::new(),
            any_transition: false,
            gap_above_lookback: false,
        });
        self.detections.len() - 1
    }

    /// The index of the detection stage for red transitions with these
    /// parameters, added when no rule set before asked for it.
    fn red_detection_stage(
        &mut self,
        photometry: usize,
        distance: ChromaticityDistance,
        lookback: Interval,
    ) -> usize {
        if let Some(index) = self.red_detections.iter().position(|stage| {
            stage.photometry == photometry
                && stage.distance == distance
                && stage.lookback == lookback
        }) {
            return index;
        }
        self.red_detections.push(RedDetectionStage {
            photometry,
            distance,
            lookback,
            transitions: Vec::new(),
            any_transition: false,
            against_black: false,
        });
        self.red_detections.len() - 1
    }

    /// The index of the counting stage that counts the transitions of
    /// `detection` within the limits of `rule` and under `admission`, added
    /// when no rule set before asked for it.
    fn counting_stage(
        &mut self,
        detection: Detection,
        rule: &FlashRule,
        admission: AdmissionRule,
        pixels: usize,
    ) -> usize {
        let transition_limit = rule.transition_limit();
        if let Some(index) = self.countings.iter().position(|stage| {
            stage.detection == detection
                && stage.transition_limit == transition_limit
                && stage.merge_interval == rule.merge_interval
                && stage.admission == admission
        }) {
            return index;
        }
        self.countings.push(CountingStage {
            detection,
            transition_limit,
            merge_interval: rule.merge_interval,
            admission,
            admitter: match admission {
                AdmissionRule::All => Admitter::All,
                AdmissionRule::FinePattern(filter) => Admitter::FinePattern {
                    filter,
                    dropped: false,
                },
                AdmissionRule::SynchronyGate { window, limit, .. } => {
                    Admitter::SynchronyGate(SynchronyGate::new(window, limit))
                }
            },
            admitted: Vec::new(),
            waiting: None,
            counter: Counter::new(self.format.width, pixels, transition_limit),
        });
        self.countings.len() - 1
    }

    /// How many stages run per frame for the selected rule sets.
    #[must_use]
    pub fn stages(&self) -> Stages {
        let counting = |kind: fn(&Detection) -> bool| {
            self.countings
                .iter()
                .filter(|stage| kind(&stage.detection))
                .count()
        };
        Stages {
            luminance: self.photometries.len(),
            detection: self.detections.len(),
            counting: counting(|detection| matches!(detection, Detection::Luminance(_))),
            red_detection: self.red_detections.len(),
            red_counting: counting(|detection| matches!(detection, Detection::Red(_))),
        }
    }

    /// Takes the next frame of the video.
    ///
    /// The stages run in the order of the analysis model: photometry,
    /// transition detection, admission, counting, flash area, failures.
    /// De-interlacing, a spatial filter and motion compensation would come
    /// before photometry. They are open points of the analysis model and do
    /// nothing: a frame is measured as it was decoded.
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
        let position = self.frames;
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

        self.measure(frame);
        let keep_from = self.detect_transitions(number);
        self.admit_transitions(
            number,
            FrameTime {
                frame: position,
                timestamp: frame.timestamp(),
            },
        );
        self.count_runs(false);
        self.code_values.keep(number, keep_from);
        for stage in &mut self.photometries {
            stage.keep(number, keep_from);
        }
        self.frames += 1;
        Ok(())
    }

    /// Converts each row of `frame` to R'G'B' once, keeps the code values,
    /// and measures luminance and the saturated-red flag under every
    /// photometric model.
    fn measure(&mut self, frame: &Frame) {
        self.code_values.start_frame();
        for stage in &mut self.photometries {
            stage.start_frame();
        }
        for index in 0..frame.height() {
            rgb_row(frame, index, &mut self.row);
            self.code_values.extend_from_slice(&self.row);
            for stage in &mut self.photometries {
                stage.measure_row(&self.row);
            }
        }
    }

    /// Finds the luminance and the red transitions of frame `number` and
    /// returns the oldest frame a lookback of a later frame can still reach.
    fn detect_transitions(&mut self, number: FrameNumber) -> FrameNumber {
        let mut keep_from = number;
        for stage in &mut self.detections {
            let reach = Reach::of(&self.clock, stage.lookback);
            keep_from = keep_from.min(reach.within);
            stage.gap_above_lookback |= reach.from < reach.within;
            let luminance = &self.photometries[stage.photometry].luminance;
            let earlier: Vec<&[u32]> = luminance.since(reach.from).collect();
            stage.any_transition = detect(
                luminance.now(),
                &earlier,
                stage.critical_difference,
                &mut stage.transitions,
            );
        }
        for stage in &mut self.red_detections {
            let reach = Reach::of(&self.clock, stage.lookback);
            keep_from = keep_from.min(reach.within);
            let photometry = &self.photometries[stage.photometry];
            let earlier: Vec<RedPlanes<'_>> = photometry
                .saturated_red
                .since(reach.from)
                .zip(self.code_values.since(reach.from))
                .map(|(saturated_red, code_values)| RedPlanes {
                    saturated_red,
                    code_values,
                })
                .collect();
            let detected = red::detect(
                RedPlanes {
                    saturated_red: photometry.saturated_red.now(),
                    code_values: self.code_values.now(),
                },
                &earlier,
                &photometry.photometer,
                stage.distance,
                &mut stage.transitions,
            );
            stage.any_transition = detected.any;
            stage.against_black |= detected.against_black;
        }
        keep_from
    }

    /// Hands the transitions of frame `number`, shown at `at`, to the
    /// admission rule of every counting stage.
    fn admit_transitions(&mut self, number: FrameNumber, at: FrameTime) {
        let window_from = self.clock.oldest_within(COUNTING_WINDOW, Edge::Outside);
        for stage in &mut self.countings {
            let within = |interval| self.clock.oldest_within(interval, Edge::Inside);
            let arrival = Arrival {
                at,
                window_from,
                merge_from: stage.merge_interval.map(within),
            };
            let found = match stage.detection {
                Detection::Luminance(index) => self.detections[index].frame_transitions(),
                Detection::Red(index) => self.red_detections[index].frame_transitions(),
            };
            stage.offer(
                found,
                number,
                arrival,
                stage.admission.interval().map(within),
                self.frame,
                &mut self.scratch,
            );
        }
    }

    /// Counts the runs of every frame whose admission is decided, measures
    /// its flash area, and opens, extends or closes the failures of every
    /// rule set. Once the video has `ended`, every frame is decided.
    fn count_runs(&mut self, ended: bool) {
        let frame_pixels = frame_pixels(self.frame);
        for (index, stage) in self.countings.iter_mut().enumerate() {
            while let Some((arrival, area)) = stage.count_next(ended, self.frame, &mut self.scratch)
            {
                for rule in &mut self.rules {
                    for kind in 0..rule.kinds.len() {
                        if rule.kinds[kind].counting != index {
                            continue;
                        }
                        let found = rule.measure(
                            area,
                            &stage.counter,
                            &arrival,
                            self.frame,
                            &mut self.scratch,
                        );
                        let transitions = rule.rule_set.luminance_flash.transition_limit() + 1;
                        let region_pixels = rule.region_pixels(frame_pixels);
                        rule.kinds[kind].track(found, arrival.at, transitions, region_pixels);
                    }
                }
            }
        }
    }

    /// Ends the video and gives the result per rule set.
    ///
    /// # Errors
    ///
    /// [`AnalysisError::NoFrames`] when no frame was pushed.
    pub fn finish(mut self) -> Result<Analysis, AnalysisError> {
        if self.frames == 0 {
            return Err(AnalysisError::NoFrames);
        }
        self.count_runs(true);
        let countings = &self.countings;
        let detections = &self.detections;
        let red_detections = &self.red_detections;
        let transfer = self.format.colour.transfer;
        let viewing_condition = self.viewing_condition;
        let results = self
            .rules
            .into_iter()
            .map(|rule| {
                let stages = || rule.kinds.iter().map(|state| &countings[state.counting]);
                let seen = Seen {
                    transfer,
                    gap_above_lookback: detections[rule.detection].gap_above_lookback,
                    merged: stages().any(|stage| stage.counter.has_merged()),
                    red_against_black: red_detections[rule.red_detection].against_black,
                    viewing_condition,
                    fine_pattern_dropped: stages().any(CountingStage::dropped_a_fine_pattern),
                };
                let interpretations = rule
                    .rule_set
                    .interpretations
                    .iter()
                    .filter(|interpretation| interpretation.relied_on.holds(&seen))
                    .copied()
                    .collect();
                let mut failures: Vec<Failure> = rule
                    .kinds
                    .into_iter()
                    .flat_map(|state| state.failures.into_iter().chain(state.open))
                    .collect();
                // The sort keeps the order of the kinds where two failures
                // begin at the same frame.
                failures.sort_by_key(|failure| failure.start.frame);
                RuleSetResult {
                    rule_set: rule.rule_set,
                    verdict: if failures.is_empty() {
                        Verdict::Pass
                    } else {
                        Verdict::Fail
                    },
                    failures,
                    photometric_model: rule.photometric_model,
                    interpretations,
                    window: rule.window,
                }
            })
            .collect();
        Ok(Analysis {
            format: self.format,
            frames: self.frames,
            viewing_condition,
            results,
        })
    }
}

/// The size of a frame with `format`.
fn frame_size(format: &FrameFormat) -> Result<FrameSize, FrameError> {
    if format.width == 0 || format.height == 0 {
        return Err(FrameError::EmptyFrame);
    }
    let width = usize::try_from(format.width).map_err(|_| FrameError::TooLarge)?;
    let height = usize::try_from(format.height).map_err(|_| FrameError::TooLarge)?;
    width.checked_mul(height).ok_or(FrameError::TooLarge)?;
    Ok(FrameSize { width, height })
}

/// Whether the rule set counts pixels in windows of the frame: for its area
/// limit, or to decide which transitions it admits.
fn measures_windows(rule_set: &RuleSet) -> bool {
    let rule = &rule_set.luminance_flash;
    matches!(rule.area.region, Region::Window { .. }) || rule.admission != Admission::All
}

/// The longest span of time any of the rule sets asks the clock about.
fn longest_interval(rule_sets: &[RuleSet]) -> Interval {
    rule_sets
        .iter()
        .flat_map(|rule_set| {
            let rule = &rule_set.luminance_flash;
            let synchrony = match rule.admission {
                Admission::All | Admission::FinePattern(_) => None,
                Admission::SynchronyGate(within) => Some(within),
            };
            [Some(rule.lookback), rule.merge_interval, synchrony]
        })
        .flatten()
        .fold(COUNTING_WINDOW, |longest, interval| {
            if interval.is_longer_than(longest) {
                interval
            } else {
                longest
            }
        })
}

/// The frames a lookback reaches from the newest frame.
struct Reach {
    /// The oldest frame inside the lookback.
    within: FrameNumber,
    /// The oldest frame the newest one is compared with.
    from: FrameNumber,
}

impl Reach {
    /// The frame before is compared even when it is older than the lookback:
    /// on a screen, one frame replaces the other in one step. Without it a
    /// video below 15 frames per second would have no transition at all, see
    /// `docs/adr/0064-the-frame-before-is-always-inside-the-lookback.md`.
    fn of(clock: &Clock, lookback: Interval) -> Self {
        let within = clock.oldest_within(lookback, Edge::Inside);
        let from = clock
            .previous()
            .map_or(within, |previous| within.min(previous));
        Self { within, from }
    }
}

/// What an analysis saw of the things an interpretation can depend on.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one fact about the video, and no two exclude each other"
)]
struct Seen {
    transfer: Transfer,
    /// Whether two consecutive frames were further apart than the lookback.
    gap_above_lookback: bool,
    /// Whether fast flashes merged at some pixel.
    merged: bool,
    /// Whether some pixel changed between a saturated red and black.
    red_against_black: bool,
    viewing_condition: ViewingCondition,
    /// Whether a transition was dropped as part of a fine, balanced pattern.
    fine_pattern_dropped: bool,
}

impl ReliedOn {
    /// Whether a verdict relied on an interpretation with this condition.
    fn holds(self, seen: &Seen) -> bool {
        match self {
            Self::Always => true,
            Self::SrgbContent => seen.transfer == Transfer::Srgb,
            Self::SdrVideoContent => seen.transfer == Transfer::SdrVideo,
            Self::PqContent => seen.transfer == Transfer::Pq,
            Self::HlgContent => seen.transfer == Transfer::Hlg,
            Self::HdrContent => matches!(seen.transfer, Transfer::Pq | Transfer::Hlg),
            Self::FrameGapAboveLookback => seen.gap_above_lookback,
            Self::FastFlashesMerged => seen.merged,
            Self::RedAgainstBlack => seen.red_against_black,
            Self::DefaultViewingCondition => !seen.viewing_condition.is_stated(),
            Self::StatedViewingCondition => seen.viewing_condition.is_stated(),
            Self::FinePatternDropped => seen.fine_pattern_dropped,
        }
    }
}
