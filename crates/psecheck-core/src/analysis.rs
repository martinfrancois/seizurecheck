//! The analysis: frames in, one verdict per rule set out.
//!
//! An [`Analyzer`] takes the frames of one video in order and checks every
//! selected rule set in the same pass. Rule sets whose limits are equal share
//! the work: photometry runs once per photometric model, transition detection
//! once per critical difference or chromaticity distance, and counting once
//! per kind of flash, transition limit and merge rule. Only the area test and
//! the failures are kept per rule set.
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
use crate::flash::clock::{Clock, ClockError, Edge, FrameNumber};
use crate::flash::counting::{Counter, FlashArea};
use crate::flash::detection::{Direction, detect};
use crate::flash::history::History;
use crate::flash::red::{self, RedPlanes};
use crate::frame::{Frame, FrameError, FrameFormat, Timestamp};
use crate::photometry::{Photometer, PhotometricModel, PhotometryError};
use crate::rule_set::{
    Admission, COUNTING_WINDOW, ChromaticityDistance, CriticalDifference, FlashKind, FlashRule,
    Interpretation, Interval, ReliedOn, RuleSet, RuleSetId,
};

pub use crate::flash::counting::Bounds;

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
    /// The largest flash area of the span, in pixels.
    pub area_pixels: u64,
    /// The pixels of the region the area limit applies to: the whole frame.
    pub region_pixels: u64,
    /// The smallest rectangle around the flash area of every frame of the
    /// span.
    pub bounds: Bounds,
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
    /// The interpretations this verdict relied on.
    pub interpretations: Vec<Interpretation>,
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
    /// The content can't be measured, for example PQ or HLG content.
    Photometry(PhotometryError),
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
            Self::Photometry(error) => error.fmt(formatter),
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

/// The run rings for one kind of transition, transition limit and merge
/// rule.
#[derive(Debug)]
struct CountingStage {
    detection: Detection,
    transition_limit: u32,
    merge_interval: Option<Interval>,
    admission: Admission,
    counter: Counter,
    /// The flash area at the newest frame.
    area: FlashArea,
}

/// One kind of flash under one rule set, with the failures found so far.
#[derive(Debug)]
struct KindState {
    kind: FlashKind,
    /// The clause a failure of this kind breaks.
    clause: &'static str,
    /// The index of the counting stage it reads.
    counting: usize,
    /// The failure that includes the newest frame.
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
}

/// One rule set with what was found so far.
#[derive(Debug)]
struct RuleState {
    rule_set: RuleSet,
    /// The index of the detection stage of its luminance transitions.
    detection: usize,
    /// The index of the detection stage of its red transitions.
    red_detection: usize,
    /// Luminance flashes, then red flashes: the order of two failures that
    /// begin at the same frame.
    kinds: [KindState; 2],
}

/// Checks the frames of one video against the selected rule sets.
#[derive(Debug)]
pub struct Analyzer {
    format: FrameFormat,
    frame_pixels: u64,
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
}

impl Analyzer {
    /// Sets up the analysis of a video whose frames all have `format`. An
    /// empty selection of rule sets is analysed too and gives no result.
    ///
    /// # Errors
    ///
    /// [`AnalysisError::Photometry`] when no photometric model exists for
    /// the content, as for PQ and HLG. [`AnalysisError::Format`] when the
    /// format has no pixels or too many.
    pub fn new(rule_sets: &[RuleSet], format: FrameFormat) -> Result<Self, AnalysisError> {
        let pixels = pixel_count(&format).map_err(AnalysisError::Format)?;
        let mut analyzer = Self {
            format,
            frame_pixels: u64::from(format.width) * u64::from(format.height),
            clock: Clock::new(longest_interval(rule_sets)),
            frames: 0,
            code_values: History::new(pixels),
            photometries: Vec::new(),
            detections: Vec::new(),
            red_detections: Vec::new(),
            countings: Vec::new(),
            rules: Vec::new(),
            row: Vec::new(),
        };
        for rule_set in rule_sets {
            let model =
                PhotometricModel::for_content(format.colour.transfer, rule_set.sdr_video_display)
                    .map_err(AnalysisError::Photometry)?;
            let photometry = analyzer.photometry_stage(model, pixels);
            // A red flash is counted within the limits of the luminance
            // flash, see
            // docs/adr/0068-a-red-flash-rule-holds-what-differs-from-the-luminance-rule.md
            let rule = &rule_set.luminance_flash;
            let red_rule = &rule_set.red_flash;
            let detection =
                analyzer.detection_stage(photometry, rule.critical_difference, rule.lookback);
            let red_detection = analyzer.red_detection_stage(
                photometry,
                red_rule.chromaticity_distance,
                rule.lookback,
            );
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
                let counting = analyzer.counting_stage(detection, rule, pixels);
                KindState::new(kind, clause, counting)
            });
            analyzer.rules.push(RuleState {
                rule_set: *rule_set,
                detection,
                red_detection,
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
    /// `detection` within the limits of `rule`, added when no rule set
    /// before asked for it.
    fn counting_stage(&mut self, detection: Detection, rule: &FlashRule, pixels: usize) -> usize {
        let transition_limit = rule.transition_limit();
        if let Some(index) = self.countings.iter().position(|stage| {
            stage.detection == detection
                && stage.transition_limit == transition_limit
                && stage.merge_interval == rule.merge_interval
                && stage.admission == rule.admission
        }) {
            return index;
        }
        self.countings.push(CountingStage {
            detection,
            transition_limit,
            merge_interval: rule.merge_interval,
            admission: rule.admission,
            counter: Counter::new(self.format.width, pixels, transition_limit),
            area: FlashArea::default(),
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
    /// transition detection, counting, flash area, failures. De-interlacing,
    /// a spatial filter and motion compensation would come before photometry.
    /// They are open points of the analysis model and do nothing: a frame is
    /// measured as it was decoded.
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
        self.count_runs(number);
        self.track_failures(FrameTime {
            frame: position,
            timestamp: frame.timestamp(),
        });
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

    /// Adds the transitions of frame `number` to the run rings and measures
    /// the flash area of every counting stage.
    fn count_runs(&mut self, number: FrameNumber) {
        let window_from = self.clock.oldest_within(COUNTING_WINDOW, Edge::Outside);
        for stage in &mut self.countings {
            let merge_from = stage
                .merge_interval
                .map(|interval| self.clock.oldest_within(interval, Edge::Inside));
            let (transitions, any_transition) = match stage.detection {
                Detection::Luminance(index) => {
                    let detection = &self.detections[index];
                    (&detection.transitions, detection.any_transition)
                }
                Detection::Red(index) => {
                    let detection = &self.red_detections[index];
                    (&detection.transitions, detection.any_transition)
                }
            };
            // A frame without a transition changes no run.
            if any_transition {
                match stage.admission {
                    Admission::All => stage.counter.record(transitions, number, merge_from),
                }
            }
            stage.area = stage.counter.flash_area(window_from);
        }
    }

    /// Applies every rule set's area limit to the flash area of each kind at
    /// the newest frame, and opens, extends or closes its failure.
    fn track_failures(&mut self, at: FrameTime) {
        for rule in &mut self.rules {
            let flash = &rule.rule_set.luminance_flash;
            for state in &mut rule.kinds {
                let area = self.countings[state.counting].area;
                let over_the_limit = area
                    .bounds
                    .filter(|_| flash.area.is_exceeded(area.pixels, self.frame_pixels));
                let Some(bounds) = over_the_limit else {
                    state.failures.extend(state.open.take());
                    continue;
                };
                match &mut state.open {
                    Some(failure) => {
                        failure.end = at;
                        failure.area_pixels = failure.area_pixels.max(area.pixels);
                        failure.bounds = failure.bounds.union(bounds);
                    }
                    None => {
                        state.open = Some(Failure {
                            kind: state.kind,
                            clause: state.clause,
                            start: at,
                            end: at,
                            transitions: flash.transition_limit() + 1,
                            area_pixels: area.pixels,
                            region_pixels: self.frame_pixels,
                            bounds,
                        });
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
    pub fn finish(self) -> Result<Analysis, AnalysisError> {
        if self.frames == 0 {
            return Err(AnalysisError::NoFrames);
        }
        let countings = &self.countings;
        let detections = &self.detections;
        let red_detections = &self.red_detections;
        let transfer = self.format.colour.transfer;
        let results = self
            .rules
            .into_iter()
            .map(|rule| {
                let seen = Seen {
                    transfer,
                    gap_above_lookback: detections[rule.detection].gap_above_lookback,
                    merged: rule
                        .kinds
                        .iter()
                        .any(|state| countings[state.counting].counter.has_merged()),
                    red_against_black: red_detections[rule.red_detection].against_black,
                };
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
                    interpretations: rule
                        .rule_set
                        .interpretations
                        .iter()
                        .filter(|interpretation| interpretation.relied_on.holds(&seen))
                        .copied()
                        .collect(),
                }
            })
            .collect();
        Ok(Analysis {
            format: self.format,
            frames: self.frames,
            results,
        })
    }
}

/// The number of pixels of a frame with `format`.
fn pixel_count(format: &FrameFormat) -> Result<usize, FrameError> {
    if format.width == 0 || format.height == 0 {
        return Err(FrameError::EmptyFrame);
    }
    let width = usize::try_from(format.width).map_err(|_| FrameError::TooLarge)?;
    let height = usize::try_from(format.height).map_err(|_| FrameError::TooLarge)?;
    width.checked_mul(height).ok_or(FrameError::TooLarge)
}

/// The longest span of time any of the rule sets asks the clock about.
fn longest_interval(rule_sets: &[RuleSet]) -> Interval {
    rule_sets
        .iter()
        .flat_map(|rule_set| {
            let rule = &rule_set.luminance_flash;
            [Some(rule.lookback), rule.merge_interval]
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
struct Seen {
    transfer: Transfer,
    /// Whether two consecutive frames were further apart than the lookback.
    gap_above_lookback: bool,
    /// Whether fast flashes merged at some pixel.
    merged: bool,
    /// Whether some pixel changed between a saturated red and black.
    red_against_black: bool,
}

impl ReliedOn {
    /// Whether a verdict relied on an interpretation with this condition.
    fn holds(self, seen: &Seen) -> bool {
        match self {
            Self::Always => true,
            Self::SrgbContent => seen.transfer == Transfer::Srgb,
            Self::SdrVideoContent => seen.transfer == Transfer::SdrVideo,
            Self::FrameGapAboveLookback => seen.gap_above_lookback,
            Self::FastFlashesMerged => seen.merged,
            Self::RedAgainstBlack => seen.red_against_black,
        }
    }
}
