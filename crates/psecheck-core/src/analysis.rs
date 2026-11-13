//! The analysis: frames in, one verdict per rule set out.
//!
//! An [`Analyzer`] takes the frames of one video in order and checks every
//! selected rule set in the same pass. Rule sets whose limits are equal share
//! the work: photometry runs once per photometric model, transition detection
//! once per critical difference, and counting once per transition limit and
//! merge rule. Only the area test and the failures are kept per rule set.
//! `docs/adr/0054-one-pass-core-with-rule-sets-as-data.md` in the repository
//! says why.
//!
//! A verdict covers what the rule sets hold today: luminance flashes on SDR
//! content. Red flashes and regular patterns are not checked yet, so a pass
//! here is not yet a pass against the whole standard.

// Every number here is compared with a limit of a standard.
#![deny(clippy::float_arithmetic)]

use core::fmt;
use std::collections::VecDeque;

use crate::conversion::rgb_row;
use crate::flash::clock::{Clock, ClockError, Edge, FrameNumber};
use crate::flash::counting::{Counter, FlashArea};
use crate::flash::detection::{Direction, detect};
use crate::frame::{Frame, FrameError, FrameFormat, Timestamp};
use crate::photometry::{Photometer, PhotometricModel, PhotometryError};
use crate::rule_set::{
    Admission, COUNTING_WINDOW, CriticalDifference, FlashKind, Interpretation, Interval, ReliedOn,
    RuleSet, RuleSetId,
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
    /// The failures in the order they began.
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
    /// Transition detection runs once per photometric model, critical
    /// difference and lookback.
    pub detection: usize,
    /// Counting runs once per detection stage, transition limit, merge
    /// interval and admission rule.
    pub counting: usize,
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

/// The luminance of the newest frames under one photometric model.
#[derive(Debug)]
struct LuminanceStage {
    model: PhotometricModel,
    photometer: Photometer,
    /// The newest frame.
    now: Vec<u32>,
    /// The frames before it that a lookback can still reach, oldest first.
    earlier: VecDeque<(FrameNumber, Vec<u32>)>,
}

impl LuminanceStage {
    /// Empties the newest frame, before the rows of the next one arrive.
    fn start_frame(&mut self) {
        self.now.clear();
    }

    /// Adds the luminance of one row of R'G'B' code values to the newest
    /// frame.
    fn measure_row(&mut self, row: &[[u16; 3]]) {
        let photometer = &self.photometer;
        self.now
            .extend(row.iter().map(|&rgb| photometer.luminance(rgb)));
    }

    /// Files the newest frame as `number` and drops the frames older than
    /// `keep_from`. The buffer of a dropped frame takes the next frame.
    fn keep(&mut self, number: FrameNumber, keep_from: FrameNumber) {
        let mut spare = Vec::new();
        while let Some((_, plane)) = self.earlier.pop_front_if(|(oldest, _)| *oldest < keep_from) {
            spare = plane;
        }
        let newest = core::mem::replace(&mut self.now, spare);
        self.earlier.push_back((number, newest));
    }
}

/// The transitions of the newest frame for one critical difference.
#[derive(Debug)]
struct DetectionStage {
    /// The index of the luminance stage it reads.
    luminance: usize,
    critical_difference: CriticalDifference,
    lookback: Interval,
    transitions: Vec<Option<Direction>>,
    /// Whether two consecutive frames were further apart than the lookback.
    gap_above_lookback: bool,
}

/// The run rings for one transition limit and merge rule.
#[derive(Debug)]
struct CountingStage {
    /// The index of the detection stage it reads.
    detection: usize,
    transition_limit: u32,
    merge_interval: Option<Interval>,
    admission: Admission,
    counter: Counter,
    /// The flash area at the newest frame.
    area: FlashArea,
}

/// One rule set with the failures found so far.
#[derive(Debug)]
struct RuleState {
    rule_set: RuleSet,
    /// The index of the counting stage it reads.
    counting: usize,
    /// The failure that includes the newest frame.
    open: Option<Failure>,
    failures: Vec<Failure>,
}

/// Checks the frames of one video against the selected rule sets.
#[derive(Debug)]
pub struct Analyzer {
    format: FrameFormat,
    frame_pixels: u64,
    clock: Clock,
    frames: u64,
    luminances: Vec<LuminanceStage>,
    detections: Vec<DetectionStage>,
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
            luminances: Vec::new(),
            detections: Vec::new(),
            countings: Vec::new(),
            rules: Vec::new(),
            row: Vec::new(),
        };
        for rule_set in rule_sets {
            let model =
                PhotometricModel::for_content(format.colour.transfer, rule_set.sdr_video_display)
                    .map_err(AnalysisError::Photometry)?;
            let luminance = analyzer.luminance_stage(model);
            let rule = &rule_set.luminance_flash;
            let detection =
                analyzer.detection_stage(luminance, rule.critical_difference, rule.lookback);
            let counting = analyzer.counting_stage(
                detection,
                rule.transition_limit(),
                rule.merge_interval,
                rule.admission,
                pixels,
            );
            analyzer.rules.push(RuleState {
                rule_set: *rule_set,
                counting,
                open: None,
                failures: Vec::new(),
            });
        }
        Ok(analyzer)
    }

    /// The index of the luminance stage for `model`, added when no rule set
    /// before asked for it.
    fn luminance_stage(&mut self, model: PhotometricModel) -> usize {
        if let Some(index) = self
            .luminances
            .iter()
            .position(|stage| stage.model == model)
        {
            return index;
        }
        let colour = &self.format.colour;
        self.luminances.push(LuminanceStage {
            model,
            photometer: Photometer::new(
                model,
                self.format.bit_depth,
                colour.range,
                colour.primaries,
            ),
            now: Vec::new(),
            earlier: VecDeque::new(),
        });
        self.luminances.len() - 1
    }

    /// The index of the detection stage with these parameters, added when no
    /// rule set before asked for it.
    fn detection_stage(
        &mut self,
        luminance: usize,
        critical_difference: CriticalDifference,
        lookback: Interval,
    ) -> usize {
        if let Some(index) = self.detections.iter().position(|stage| {
            stage.luminance == luminance
                && stage.critical_difference == critical_difference
                && stage.lookback == lookback
        }) {
            return index;
        }
        self.detections.push(DetectionStage {
            luminance,
            critical_difference,
            lookback,
            transitions: Vec::new(),
            gap_above_lookback: false,
        });
        self.detections.len() - 1
    }

    /// The index of the counting stage with these parameters, added when no
    /// rule set before asked for it.
    fn counting_stage(
        &mut self,
        detection: usize,
        transition_limit: u32,
        merge_interval: Option<Interval>,
        admission: Admission,
        pixels: usize,
    ) -> usize {
        if let Some(index) = self.countings.iter().position(|stage| {
            stage.detection == detection
                && stage.transition_limit == transition_limit
                && stage.merge_interval == merge_interval
                && stage.admission == admission
        }) {
            return index;
        }
        self.countings.push(CountingStage {
            detection,
            transition_limit,
            merge_interval,
            admission,
            counter: Counter::new(self.format.width, pixels, transition_limit),
            area: FlashArea::default(),
        });
        self.countings.len() - 1
    }

    /// How many stages run per frame for the selected rule sets.
    #[must_use]
    pub fn stages(&self) -> Stages {
        Stages {
            luminance: self.luminances.len(),
            detection: self.detections.len(),
            counting: self.countings.len(),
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

        self.measure_luminance(frame);
        let keep_from = self.detect_transitions(number);
        self.count_runs(number);
        self.track_failures(FrameTime {
            frame: position,
            timestamp: frame.timestamp(),
        });
        for stage in &mut self.luminances {
            stage.keep(number, keep_from);
        }
        self.frames += 1;
        Ok(())
    }

    /// Converts each row of `frame` to R'G'B' once and measures its luminance
    /// under every photometric model.
    fn measure_luminance(&mut self, frame: &Frame) {
        for stage in &mut self.luminances {
            stage.start_frame();
        }
        for index in 0..frame.height() {
            rgb_row(frame, index, &mut self.row);
            for stage in &mut self.luminances {
                stage.measure_row(&self.row);
            }
        }
    }

    /// Finds the transitions of frame `number` and returns the oldest frame a
    /// lookback of a later frame can still reach.
    fn detect_transitions(&mut self, number: FrameNumber) -> FrameNumber {
        let previous = self.clock.previous();
        let mut keep_from = number;
        for stage in &mut self.detections {
            let within = self.clock.oldest_within(stage.lookback, Edge::Inside);
            keep_from = keep_from.min(within);
            // The frame before is compared even when it is older than the
            // lookback: on a screen, one frame replaces the other in one
            // step. Without it a video below 15 frames per second would have
            // no transition at all, see
            // docs/adr/0064-the-frame-before-is-always-inside-the-lookback.md
            let from = match previous {
                Some(previous) if within > previous => {
                    stage.gap_above_lookback = true;
                    previous
                }
                _ => within,
            };
            let luminance = &self.luminances[stage.luminance];
            let earlier: Vec<&[u32]> = luminance
                .earlier
                .iter()
                .rev()
                .take_while(|(frame, _)| *frame >= from)
                .map(|(_, plane)| plane.as_slice())
                .collect();
            detect(
                &luminance.now,
                &earlier,
                stage.critical_difference,
                &mut stage.transitions,
            );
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
            match stage.admission {
                Admission::All => stage.counter.record(
                    &self.detections[stage.detection].transitions,
                    number,
                    merge_from,
                ),
            }
            stage.area = stage.counter.flash_area(window_from);
        }
    }

    /// Applies every rule set's area limit to the flash area at the newest
    /// frame, and opens, extends or closes its failure.
    fn track_failures(&mut self, at: FrameTime) {
        for rule in &mut self.rules {
            let flash = &rule.rule_set.luminance_flash;
            let area = self.countings[rule.counting].area;
            let over_the_limit = area
                .bounds
                .filter(|_| flash.area.is_exceeded(area.pixels, self.frame_pixels));
            let Some(bounds) = over_the_limit else {
                rule.failures.extend(rule.open.take());
                continue;
            };
            match &mut rule.open {
                Some(failure) => {
                    failure.end = at;
                    failure.area_pixels = failure.area_pixels.max(area.pixels);
                    failure.bounds = failure.bounds.union(bounds);
                }
                None => {
                    rule.open = Some(Failure {
                        kind: FlashKind::Luminance,
                        clause: flash.clause,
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

    /// Ends the video and gives the result per rule set.
    ///
    /// # Errors
    ///
    /// [`AnalysisError::NoFrames`] when no frame was pushed.
    pub fn finish(self) -> Result<Analysis, AnalysisError> {
        if self.frames == 0 {
            return Err(AnalysisError::NoFrames);
        }
        let transfer = self.format.colour.transfer;
        let countings = &self.countings;
        let detections = &self.detections;
        let results = self
            .rules
            .into_iter()
            .map(|rule| {
                let counting = &countings[rule.counting];
                let merged = counting.counter.has_merged();
                let gap_above_lookback = detections[counting.detection].gap_above_lookback;
                let mut failures = rule.failures;
                failures.extend(rule.open);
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
                        .filter(|interpretation| {
                            interpretation
                                .relied_on
                                .holds(transfer, gap_above_lookback, merged)
                        })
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

impl ReliedOn {
    /// Whether a verdict on content with `transfer` relied on an
    /// interpretation with this condition.
    fn holds(
        self,
        transfer: crate::colour::Transfer,
        gap_above_lookback: bool,
        merged: bool,
    ) -> bool {
        use crate::colour::Transfer;
        match self {
            Self::Always => true,
            Self::SrgbContent => transfer == Transfer::Srgb,
            Self::SdrVideoContent => transfer == Transfer::SdrVideo,
            Self::FrameGapAboveLookback => gap_above_lookback,
            Self::FastFlashesMerged => merged,
        }
    }
}
