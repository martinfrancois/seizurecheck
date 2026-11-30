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

use core::fmt;
use core::num::NonZeroUsize;
mod red_cohorts;

use crate::bands::Bands;
use crate::colour::{Primaries, Transfer};
use crate::conversion::rgb_row_into;
use crate::flash::admission::{FinePatternFilter, FrameSize, Scratch, SynchronyGate};
use crate::flash::balance::Boxes;
use crate::flash::clock::{Clock, ClockError, Edge, FIRST_FRAME_NUMBER, FrameNumber};
use crate::flash::concurrent::SmallBursts;
use crate::flash::counting::{Counter, FlashArea, RunReadings};
use crate::flash::detection::{Direction, Extrema, detect, detect_with_origins};
use crate::flash::extended::{ExtendedFlashingState, Near};
use crate::flash::history::History;
use crate::flash::red::{self, RedPlanes};
use crate::flash::scene::SceneChanges;
use crate::flash::tier::RunStrengths;
use crate::frame::{Frame, FrameError, FrameFormat, Timestamp};
use crate::pattern::{
    Band, DetectorKey, GreyCodes, PatternDetector, PatternResult, PatternRuleState, Staging,
    Timeline,
};
use crate::photometry::{LUMINANCE_UNITS_PER_CD_M2, Photometer, PhotometricModel};
use crate::rule_set::{
    Admission, AreaLimit, AreaTest, COUNTING_WINDOW, ChromaticityDistance, CriticalDifference,
    ExtendedFlashing, Findings, FlashKind, FlashRule, Interpretation, Interval, Lenient,
    LenientReading, LuminanceTransition, MOTION_COUNTS_AS_FLASHING, Numbers, PatternRule, Readings,
    Region, RelaxedTier, ReliedOn, RuleSet, RuleSetId, SceneChangeRule, StrengthLimit,
};
use crate::time_range::{Limits, Margins, Place, TimeRange};
use crate::viewing_condition::ViewingCondition;

pub use crate::flash::balance::BalancedTransitions;
pub use crate::flash::counting::Bounds;
pub use crate::viewing_condition::Window;

/// A flash on an object that moves: the analysis compares each pixel with
/// itself and follows no object, so a patch that flashes while it crosses
/// the frame fast enough gives no pixel more transitions than the limit.
/// Why the report names it:
/// `docs/adr/0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md`.
const MOVING_FLASHES: &str = "flashes on a moving object";

/// A flash between the two fields of an interlaced frame: the analysis
/// measures the frame as decoded, both fields woven into one picture at the
/// frame's time, so a change from one field to the other is never a
/// transition. Why the report names it: the record of [`MOVING_FLASHES`].
const FLASHES_BETWEEN_FIELDS: &str = "flashes between the two fields of an interlaced frame";

/// What psecheck does not check yet in a video, in words a report prints next
/// to the verdicts. A pass means the video stays within the limits the rule
/// set checks today, and these are not among them. `interlaced` says whether
/// any frame of the video holds two fields. Remove an entry in the change
/// that starts checking it.
#[must_use]
pub fn not_checked(interlaced: bool) -> Vec<&'static str> {
    let mut items = vec![MOVING_FLASHES];
    if interlaced {
        items.push(FLASHES_BETWEEN_FIELDS);
    }
    items
}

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

/// Which limit of a rule set a failure breaks.
///
/// The limits of a relaxed tier and of scene changes are decided in
/// `docs/adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md`.
///
/// Not `#[non_exhaustive]`: the command's report names every variant, so a new one must stop
/// its build, see `docs/adr/0148-the-mapping-matches-the-cores-enums-without-a-wildcard-arm.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    /// More flashes within one second than the flash limit, on more than the
    /// area limit.
    Flashes,
    /// Under a relaxed tier: more flashes within one second than the tier
    /// allows, on more than the area limit.
    RelaxedFlashes,
    /// Under a relaxed tier: flashes with a stronger luminance change than
    /// the tier allows, on more than the area limit.
    RelaxedStrength,
    /// Under a relaxed tier: flashing above the flash limit that went on for
    /// longer than the tier allows.
    RelaxedDuration {
        /// The first transition of the flashing: the oldest within one
        /// second of the frame at which the flashing first needed the tier.
        since: FrameTime,
        /// The latest transition of the flashing up to the end of the
        /// failure.
        until: FrameTime,
    },
    /// More scene changes within one second than the rule allows.
    SceneChanges,
}

/// One unbroken span of frames in which a limit of a rule set is broken.
///
/// What a failure reports is decided in
/// `docs/adr/0066-a-failure-is-an-unbroken-span-of-frames-over-the-area-limit.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Failure {
    /// The kind of flash. A failure for scene changes is a luminance flash.
    pub kind: FlashKind,
    /// The clause of the standard that the video breaks.
    pub clause: &'static str,
    /// The limit of that clause that the video breaks.
    pub limit: Limit,
    /// The first frame at which the limit is broken.
    pub start: FrameTime,
    /// The last frame of the span.
    pub end: FrameTime,
    /// The transitions within one second that every pixel of the flash area
    /// saw: one more than the limit allows. This failure measurement is a
    /// lower bound; the count timeline also records below-limit counts.
    /// For scene changes, the runs of scene changes
    /// within one second, counted the same way.
    pub transitions: u32,
    /// The largest flash area of the span, in pixels. Where the area limit
    /// is measured in a window, these are the pixels of the flash area
    /// inside the one window that holds the most of them. For scene changes,
    /// the most pixels that took part in one scene change of the span.
    pub area_pixels: u64,
    /// The pixels of the region the area limit is a share of: the whole
    /// frame, or one window. A window can be larger than the frame, see
    /// [`RuleSetResult::window`]. Where the area limit applies to each
    /// transition, as under the Trace Center 2024 proposal, the flash area
    /// was not compared with it, and `area_pixels` can be any share of this
    /// number.
    pub region_pixels: u64,
    /// The smallest rectangle around the flash area of every frame of the
    /// span. For scene changes, the whole frame.
    pub bounds: Bounds,
    /// The window that held the most pixels of the flash area, at the frame
    /// with the largest `area_pixels`: the first such window in row order,
    /// clipped to the frame. `None` where the flash area is measured on the
    /// whole frame, and where the area limit applies to each transition.
    pub window: Option<Bounds>,
    /// A display focus for a Trace failure at its first reported frame: the
    /// window containing the most pixels over the transition-count limit,
    /// with ties resolved in row order and its size clipped to the frame.
    /// It changes no measured area or verdict. `None` for other rule sets.
    pub focus: Option<Bounds>,
    /// How many of the transitions of the flash area are balanced, added up
    /// over the frames of the span. Under a relaxed tier the flash area is
    /// the pixels over the flash limit, for each limit of the tier. `None`
    /// for a red flash, for scene changes, and where the flash area has fewer
    /// transitions over the span than one box has pixels. It changes nothing else
    /// of the failure, see
    /// `docs/adr/0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md`.
    pub balanced_transitions: Option<BalancedTransitions>,
    /// What the lenient readings the rule set evaluates do to the failure.
    pub lenient: LenientOutcome,
    /// At least one reported frame has a synchronized red-flash witness.
    pub synchronized_red: bool,
}

/// What the lenient readings a rule set evaluates do to one failure. A
/// reading removes a failure when no frame of the failure breaks its limit
/// under that reading. Decided in
/// `docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LenientOutcome {
    /// The readings that each remove the failure when read leniently alone.
    /// [`RuleSetResult::rests_on`] names their interpretations.
    pub rests_on: Readings,
    /// Whether the failure is removed when the readings the rule set
    /// evaluates, of the interpretations the verdict relied on, are read
    /// leniently together.
    pub removed_together: bool,
}

impl LenientOutcome {
    /// The outcome of a frame that breaks its limit under every reading.
    pub(crate) const REMAINS: Self = Self {
        rests_on: Readings::NONE,
        removed_together: false,
    };

    /// The outcome of a span that holds the frames of both: a reading
    /// removes it only when it removes every frame.
    pub(crate) fn and(self, other: Self) -> Self {
        Self {
            rests_on: self.rests_on.intersection(other.rests_on),
            removed_together: self.removed_together && other.removed_together,
        }
    }

    /// The outcome of one frame of a failure: under each reading of
    /// `evaluated` alone and under all of them together, whether the frame
    /// still breaks its limit, as `breaks` says for a set of readings.
    pub(crate) fn of_frame(
        evaluated: &[LenientReading],
        mut breaks: impl FnMut(Readings) -> bool,
    ) -> Self {
        let all = evaluated
            .iter()
            .fold(Readings::NONE, |all, &reading| all.with(reading));
        let rests_on = evaluated.iter().fold(Readings::NONE, |rests_on, &reading| {
            if breaks(Readings::NONE.with(reading)) {
                rests_on
            } else {
                rests_on.with(reading)
            }
        });
        Self {
            rests_on,
            removed_together: !breaks(all),
        }
    }
}

impl Failure {
    fn with_synchronized_area(mut self, sampled: Option<Self>) -> Self {
        self.synchronized_red = true;
        if let Some(other) = sampled {
            let measure = |failure: Self| OverTheLimit {
                area_pixels: failure.area_pixels,
                bounds: failure.bounds,
                window: failure.window,
            };
            let both = measure(self).combine(measure(other));
            self.area_pixels = both.area_pixels;
            self.bounds = both.bounds;
            self.window = both.window;
            self.lenient = self.lenient.and(other.lenient);
        }
        self
    }

    /// The kind of finding the failure is.
    #[must_use]
    pub fn findings(&self) -> Findings {
        match (self.limit, self.kind) {
            (Limit::SceneChanges, _) => Findings::SCENE_CHANGES,
            (_, FlashKind::Luminance) => Findings::LUMINANCE_FLASHES,
            (_, FlashKind::Red) => Findings::RED_FLASHES,
        }
    }

    /// The interpretations the failure names besides those its rule set
    /// relies on for every failure: that motion counts as flashing, when
    /// enough of its transitions are balanced, as
    /// [`BalancedTransitions::name_the_interpretation`] decides. The failure
    /// does not rest on it. Whether the video would pass under a reading
    /// without motion is not known.
    pub fn interpretations(&self) -> impl Iterator<Item = Interpretation> + use<> {
        self.balanced_transitions
            .filter(|balanced| balanced.name_the_interpretation())
            .map(|_| MOTION_COUNTS_AS_FLASHING)
            .into_iter()
    }

    /// Makes the span one frame longer, by what `newest` holds for that
    /// frame.
    fn extend_by(&mut self, newest: Self) {
        self.synchronized_red |= newest.synchronized_red;
        self.lenient = self.lenient.and(newest.lenient);
        self.end = newest.end;
        self.limit = newest.limit;
        self.bounds = self.bounds.union(newest.bounds);
        self.balanced_transitions =
            BalancedTransitions::sum(self.balanced_transitions, newest.balanced_transitions);
        if newest.area_pixels > self.area_pixels {
            self.area_pixels = newest.area_pixels;
            self.window = newest.window;
        }
    }
}

/// What a warning is about.
///
/// Not `#[non_exhaustive]`: the command's report names every variant, so a new one must stop
/// its build, see `docs/adr/0148-the-mapping-matches-the-cores-enums-without-a-wildcard-arm.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WarningKind {
    /// Flashing above the flash limit that the rule set does not fail,
    /// because it stayed within every limit of the relaxed tier.
    RelaxedTier,
    /// Frames near the limit that fill at least 80% of a five-second span.
    /// The text names flashing for more than five seconds as a possible risk
    /// without a limit.
    ExtendedFlashing,
}

/// One unbroken span of frames with a finding that does not change the
/// verdict.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Warning {
    /// What the warning is about.
    pub kind: WarningKind,
    /// The clause of the standard the warning rests on.
    pub clause: &'static str,
    /// The first frame of the span.
    pub start: FrameTime,
    /// The last frame of the span.
    pub end: FrameTime,
    /// The largest flash area of the span, in pixels.
    pub area_pixels: u64,
    /// The pixels of the region the area limit is a share of: the whole
    /// frame.
    pub region_pixels: u64,
    /// The smallest rectangle around the flash area of every frame of the
    /// span.
    pub bounds: Bounds,
}

/// What a whole-video count measures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountKind {
    /// Area-qualified luminance transitions.
    Luminance,
    /// Area-qualified red transitions.
    Red,
    /// Admitted scene changes.
    SceneChange,
}

/// A nonzero count over consecutive analysed frames. The end is exclusive
/// when later than the start. Equal endpoints record a sample without a
/// known display duration, including a frame at a requested range's end.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct CountStretch {
    /// What was counted.
    pub kind: CountKind,
    /// The first frame with this count.
    pub start: Timestamp,
    /// The next frame's start, or the stated video end. Without a stated
    /// end, the final stretch ends at the last frame's start. A time range
    /// clips it to its end, rounded up to a frame-time-base tick.
    pub end: Timestamp,
    /// Runs in the trailing second supported by the required area.
    pub count: u32,
    /// The retained history is full, so the actual count is at least this value.
    pub lower_bound: bool,
}

/// Consecutive counts of one kind, with zero stretches omitted.
#[derive(Debug, Default)]
struct Counts {
    open: Option<CountStretch>,
    closed: Vec<CountStretch>,
}

impl Counts {
    fn track(&mut self, kind: CountKind, at: Timestamp, count: u32, cap: u32) {
        if let Some(open) = &mut self.open {
            open.end = at;
            if open.count == count {
                return;
            }
        }
        self.closed.extend(self.open.take());
        if count > 0 {
            self.open = Some(CountStretch {
                kind,
                start: at,
                end: at,
                count,
                lower_bound: count == cap,
            });
        }
    }

    fn finish(mut self, end: Option<i64>, range_end: Option<i64>) -> Vec<CountStretch> {
        if let (Some(open), Some(end)) = (&mut self.open, end) {
            open.end.pts = end;
        }
        self.closed.extend(self.open);
        if let Some(end) = range_end {
            for stretch in &mut self.closed {
                stretch.end.pts = stretch.end.pts.min(end);
            }
        }
        self.closed
    }
}

/// The result of one rule set.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct RuleSetResult {
    /// The rule set, with its limits, its analysis version and whether its
    /// verdicts are provisional.
    pub rule_set: RuleSet,
    /// Fail when the result holds any failure or pattern failure, else pass.
    pub verdict: Verdict,
    /// The verdict with the lenient readings psecheck evaluates for the rule
    /// set, of the interpretations the verdict relied on, read together: Pass
    /// when each failure and pattern failure is gone then. Readings psecheck
    /// does not evaluate stay as applied, so a pass here is a pass under the
    /// evaluated readings only,
    /// see `docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md`.
    pub verdict_under_lenient_readings: Verdict,
    /// The flash and scene change failures in the order they began. Where
    /// several begin at the same frame, the flash limit of luminance flashes
    /// comes first, then the limits of a relaxed tier in the order flashes,
    /// strength, duration, then red flashes, then scene changes.
    pub failures: Vec<Failure>,
    /// Nonzero, area-qualified transition and scene-change counts throughout
    /// the reported frames, including passing frames.
    pub transition_counts: Vec<CountStretch>,
    /// The warnings of the flash check in the order they began. A warning
    /// never changes the verdict.
    pub warnings: Vec<Warning>,
    /// The failures and warnings of the pattern check, or `None` when the
    /// rule set's text has no pattern rule.
    pub pattern: Option<PatternResult>,
    /// The photometric model the verdict measured the video with. The
    /// content's transfer function and the rule set's display for SDR video
    /// decide it.
    pub photometric_model: PhotometricModel,
    /// The rule set's numbers the verdict measured the video with: those
    /// for HDR content on PQ and HLG content, unless the rule set holds
    /// content that stays at or below a level of light to those for SDR
    /// content, see [`RuleSet::hdr_numbers_above_cd_m2`].
    pub numbers: Numbers,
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

impl RuleSetResult {
    /// The interpretations of the rule set whose lenient reading alone
    /// removes the finding with the outcome `lenient`.
    pub fn rests_on(
        &self,
        lenient: LenientOutcome,
    ) -> impl Iterator<Item = &'static Interpretation> + use<> {
        self.rule_set
            .evaluated()
            .filter(move |&(_, reading)| lenient.rests_on.contains(reading))
            .map(|(interpretation, _)| interpretation)
    }

    /// The interpretations the verdict relied on that can decide a finding
    /// of `kind` and whose lenient reading psecheck evaluates.
    pub fn evaluated_for(&self, kind: Findings) -> impl Iterator<Item = &Interpretation> {
        self.relied_on_for(kind).filter(|interpretation| {
            matches!(
                self.rule_set.lenient_of(interpretation),
                Lenient::Evaluated(_)
            )
        })
    }

    /// The interpretations the verdict relied on that can decide a finding
    /// of `kind` and have a lenient reading that psecheck does not evaluate,
    /// because it needs a second stage.
    pub fn not_evaluated_for(&self, kind: Findings) -> impl Iterator<Item = &Interpretation> {
        self.relied_on_for(kind).filter(|interpretation| {
            matches!(
                self.rule_set.lenient_of(interpretation),
                Lenient::NeedsASecondStage(_)
            )
        })
    }

    /// The readings evaluated on the evidence for this failure. Synchronized
    /// red has its own entry for the unevaluated leading-edge allowance.
    pub fn evaluated_for_flash(&self, failure: &Failure) -> impl Iterator<Item = &Interpretation> {
        let synchronized = failure.synchronized_red;
        self.evaluated_for(failure.findings())
            .filter(move |reading| {
                !synchronized
                    || !matches!(
                        self.rule_set.lenient_of(reading),
                        Lenient::Evaluated(LenientReading::LeadingEdgesFramesApart { .. })
                    )
            })
    }

    /// The readings requiring an additional analysis for this failure.
    pub fn not_evaluated_for_flash(
        &self,
        failure: &Failure,
    ) -> impl Iterator<Item = &Interpretation> {
        let synchronized = failure.synchronized_red;
        self.not_evaluated_for(failure.findings())
            .filter(move |reading| {
                if synchronized {
                    !reading.is_sampled_flash_area()
                } else {
                    reading.id != crate::rule_set::SYNCHRONIZED_RED_PACING.id
                }
            })
    }

    /// The interpretations the verdict relied on that can decide a finding
    /// of `kind`.
    fn relied_on_for(&self, kind: Findings) -> impl Iterator<Item = &Interpretation> {
        self.interpretations
            .iter()
            .filter(move |interpretation| interpretation.applies_to.contains(kind))
    }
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
    /// transition limit, ring size, merge interval and admission rule.
    pub counting: usize,
    /// Detection of red transitions runs once per photometric model,
    /// chromaticity distance and lookback.
    pub red_detection: usize,
    /// Counting of red transitions runs once per red detection stage,
    /// transition limit, ring size, merge interval and admission rule.
    pub red_counting: usize,
}

/// Why a video can't be analysed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum AnalysisError {
    /// The format has no pixels, or more than this platform can address.
    Format(FrameError),
    /// Cinema-white P3 with HLG has no adopted display rendering model.
    HlgWithCinemaWhite,
    /// The format has 2^32 pixels or more, and a selected rule set measures
    /// windows, whose pixels are counted in 32 bits.
    TooManyPixels,
    /// A selected rule set has a relaxed tier or a rule for scene changes
    /// together with an area limit in a window or an admission rule. The
    /// analysis measures a tier and scene changes on the whole frame, from
    /// every transition.
    TierOrSceneChangesNotOnTheWholeFrame(RuleSetId),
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
    /// The analysis was limited to a time range after a frame was given.
    TimeRangeAfterTheFirstFrame,
    /// No frame of the video starts inside the time range the analysis was
    /// limited to.
    NoFrameInTheTimeRange,
    /// The system did not start the threads the analysis was asked to use.
    ThreadsNotStarted,
}

impl fmt::Display for AnalysisError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format(error) => write!(formatter, "the format can't be analysed: {error}"),
            Self::HlgWithCinemaWhite => formatter.write_str(
                "cannot analyse colour combination \"smpte431/arib-std-b67\": a supported display model is required",
            ),
            Self::TooManyPixels => write!(
                formatter,
                "the frame has more than {} pixels, the most a rule set that measures windows can count",
                u32::MAX
            ),
            Self::TierOrSceneChangesNotOnTheWholeFrame(rule_set) => write!(
                formatter,
                "the rule set {} has a relaxed tier or a rule for scene changes together with an area limit in a window or an admission rule, which the analysis can't combine",
                rule_set.as_str()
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
            Self::TimeRangeAfterTheFirstFrame => formatter.write_str(
                "a time range must be set before the first frame of the video is given",
            ),
            Self::NoFrameInTheTimeRange => formatter.write_str(
                "no frame of the video starts inside the time range, so there is nothing to give a verdict on",
            ),
            Self::ThreadsNotStarted => {
                formatter.write_str("the system did not start the threads for the analysis")
            }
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
    /// The levels of light a rule set asks about: whether some pixel went
    /// above them.
    levels: Vec<Level>,
}

/// Whether some pixel of the frames measured so far went above a luminance.
#[derive(Clone, Copy, Debug)]
struct Level {
    /// The luminance, in units of 1/65,536 cd/m2.
    luminance: u32,
    exceeded: bool,
}

impl PhotometryStage {
    /// Adds frame `number` as the newest, before its rows arrive, and drops
    /// the frames older than `keep_from`.
    fn start_frame(&mut self, number: FrameNumber, keep_from: FrameNumber) {
        self.luminance.start_frame(number, keep_from);
        self.saturated_red.start_frame(number, keep_from);
    }

    /// Measures the luminance and the saturated-red flag of the newest
    /// frame from its R'G'B' `code_values`, one band at a time.
    fn measure(&mut self, code_values: &[[u16; 3]], bands: &Bands) {
        let photometer = &self.photometer;
        bands.map_two(
            self.luminance.now_mut(),
            self.saturated_red.now_mut(),
            |first, luminance, saturated_red| {
                let code_values = &code_values[first..][..luminance.len()];
                for ((&rgb, luminance), saturated_red) in
                    code_values.iter().zip(luminance).zip(saturated_red)
                {
                    (*luminance, *saturated_red) = photometer.luminance_and_saturated_red(rgb);
                }
            },
        );
    }

    /// Asks whether some pixel goes above `luminance`.
    fn watch(&mut self, luminance: u32) {
        if !self.levels.iter().any(|level| level.luminance == luminance) {
            self.levels.push(Level {
                luminance,
                exceeded: false,
            });
        }
    }

    /// Notes the levels that a pixel of the newest frame goes above. A level
    /// once exceeded needs no more looking at.
    fn note_levels(&mut self) {
        let now = self.luminance.now();
        for level in self.levels.iter_mut().filter(|level| !level.exceeded) {
            level.exceeded = now.iter().any(|&luminance| luminance > level.luminance);
        }
    }

    /// Whether some pixel went above `luminance`, which [`Self::watch`] asked
    /// about.
    fn exceeded(&self, luminance: u32) -> bool {
        self.levels
            .iter()
            .any(|level| level.luminance == luminance && level.exceeded)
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
    luminance_transition: LuminanceTransition,
    extrema: Vec<Extrema>,
    transitions: Vec<Option<Direction>>,
    /// Whether a rule set asks how strong the transitions are.
    measures_origins: bool,
    /// The luminance each transition of the newest frame is measured from,
    /// when a rule set asks.
    origins: Vec<u32>,
    /// Whether any pixel has a transition at the newest frame.
    any_transition: bool,
}

/// A reading that follows gradual red changes, with its state per pixel.
#[derive(Debug)]
enum GradualRed {
    SingleChannel(Vec<red::ChannelLeg>),
    RedShare(Vec<red::ShareExtrema>),
}

/// The red transitions of the newest frame for one chromaticity distance.
#[derive(Debug)]
struct RedDetectionStage {
    /// The reading the stage applies in place of the sampled comparison.
    gradual: Option<GradualRed>,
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
    /// Detects qualifying extrema with constant state per pixel, from
    /// `before`, the luminance of the frame before, `None` at the first
    /// frame, to `now`.
    fn detect_extrema(&mut self, before: Option<&[u32]>, now: &[u32], bands: &Bands) {
        self.extrema.resize(now.len(), Extrema::default());
        self.transitions.resize(now.len(), None);
        let critical = self.critical_difference;
        let any = bands.map_two(
            &mut self.extrema,
            &mut self.transitions,
            |first, extrema, transitions| {
                let mut any = false;
                let now = &now[first..][..extrema.len()];
                if let Some(before) = before {
                    let before = &before[first..][..extrema.len()];
                    for (((state, transition), &value), &before) in
                        extrema.iter_mut().zip(transitions).zip(now).zip(before)
                    {
                        *transition = state.advance(Some(before), value, critical);
                        any |= transition.is_some();
                    }
                } else {
                    for ((state, transition), &value) in
                        extrema.iter_mut().zip(transitions).zip(now)
                    {
                        *transition = state.advance(None, value, critical);
                        any |= transition.is_some();
                    }
                }
                any
            },
        );
        self.any_transition = any.contains(&true);
        if self.measures_origins {
            self.origins.clear();
            self.origins
                .extend(self.extrema.iter().zip(&self.transitions).zip(now).map(
                    |((state, transition), &value)| {
                        if transition.is_some() {
                            state.origin()
                        } else {
                            value
                        }
                    },
                ));
        }
    }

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
#[derive(Clone, Debug)]
enum Admitter {
    All,
    FinePattern {
        filter: FinePatternFilter,
        /// Whether the filter dropped any transition so far.
        dropped: bool,
    },
    SynchronyGate(SynchronyGate<Arrival>),
}

/// A frame whose runs a counting stage has counted.
#[derive(Clone, Copy, Debug)]
struct Counted {
    number: FrameNumber,
    arrival: Arrival,
    /// Whether the frame has an admitted transition, which the stage's
    /// `admitted` then holds.
    has_transitions: bool,
    /// The pixels with more runs than the stage's transition limit.
    area: FlashArea,
    /// How many of the frame's transitions at those pixels are balanced,
    /// for luminance transitions.
    balanced: Option<BalancedTransitions>,
}

/// The run rings for one kind of transition, transition limit, ring size,
/// merge rule and admission rule.
#[derive(Debug)]
struct CountingStage {
    detection: Detection,
    transition_limit: u32,
    /// Every transition limit a rule set counting here asks the rings about:
    /// the transition limit itself, and the one of a relaxed tier. Sorted,
    /// each once.
    limits: Vec<u32>,
    /// The fewest frames between leading edges that a rule set counting
    /// here reads leniently, when one does.
    leading_edges: Option<u32>,
    merge_interval: Option<Interval>,
    admission: AdmissionRule,
    admitter: Admitter,
    /// The admitted transitions of the frame that is counted next.
    admitted: Vec<Option<Direction>>,
    /// The frame that is counted next, under an admission rule that decides
    /// a frame as it arrives.
    waiting: Option<Waiting>,
    counter: Counter,
    /// The stage that counts in place of this one, which merges fast
    /// flashes, while no two frames have come within its merge interval:
    /// until then no run can merge, and the stage named here, the same but
    /// without a merge interval, has the same runs. `None` once this stage
    /// counts on its own. See
    /// `docs/adr/0123-rule-sets-share-a-counting-stage-while-their-runs-are-the-same.md`.
    stand_in: Option<usize>,
}

impl CountingStage {
    /// Takes the transitions of the frame `number`. `synchronised_from` is
    /// the oldest frame within the synchrony interval before it, under an
    /// admission rule with such an interval. The fine pattern test runs on
    /// the threads of `bands`.
    #[expect(
        clippy::too_many_arguments,
        reason = "the frame's transitions and times, and the buffers and threads the admission rules work with; a struct would be built for this call alone"
    )]
    fn offer(
        &mut self,
        found: FrameTransitions<'_>,
        number: FrameNumber,
        arrival: Arrival,
        synchronised_from: Option<FrameNumber>,
        frame: FrameSize,
        scratch: &mut Scratch,
        bands: &Bands,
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
                    *dropped |=
                        filter.admit(found.of_pixels, frame, scratch, &mut self.admitted, bands);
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
        boxes: Boxes,
        bands: &Bands,
    ) -> Option<Counted> {
        let Waiting {
            number,
            arrival,
            has_transitions,
        } = match &mut self.admitter {
            Admitter::All | Admitter::FinePattern { .. } => self.waiting.take(),
            Admitter::SynchronyGate(gate) => gate
                .next_decided(ended, frame, scratch, &mut self.admitted, bands)
                .map(|(number, arrival)| Waiting {
                    number,
                    arrival,
                    has_transitions: true,
                }),
        }?;
        // A frame without a transition changes no run.
        if has_transitions {
            self.counter.record(
                &self.admitted,
                number,
                arrival.window_from,
                arrival.merge_from,
                bands,
            );
        }
        let over_the_limit = runs_over(self.transition_limit);
        // Red flash failures report no balance, so a red stage measures none.
        let balanced = (has_transitions && matches!(self.detection, Detection::Luminance(_)))
            .then(|| self.counter.with_runs(over_the_limit, arrival.window_from))
            .flatten()
            .and_then(|over| boxes.measure(over, &self.admitted, bands));
        Some(Counted {
            number,
            arrival,
            has_transitions,
            area: self
                .counter
                .flash_area(over_the_limit, arrival.window_from, bands),
            balanced,
        })
    }

    /// Whether the admission rule dropped a transition as part of a fine,
    /// balanced pattern.
    fn dropped_a_fine_pattern(&self) -> bool {
        matches!(self.admitter, Admitter::FinePattern { dropped: true, .. })
    }

    /// Whether this stage can count in place of `merging` while no run of
    /// `merging` can merge: it is the same stage without a merge interval.
    /// The admission rule decides a frame as it arrives, so that this stage
    /// has counted every frame before the first one that can merge.
    fn can_stand_in_for(&self, merging: &Self) -> bool {
        self.merge_interval.is_none()
            && merging.merge_interval.is_some()
            && merging.admission.interval().is_none()
            && self.detection == merging.detection
            && self.transition_limit == merging.transition_limit
            && self.limits == merging.limits
            && self.admission == merging.admission
    }
}

/// A frame a counting stage has counted, as the rule sets that read the stage
/// see it. It holds the stage, whose rings are as the frame left them, and
/// what the analysis lends for measuring the frame: its other stages, its
/// buffers and its threads.
struct CountedFrame<'a> {
    counted: Counted,
    /// The stage that counted the frame.
    stage: &'a CountingStage,
    size: FrameSize,
    /// The frames whose findings are reported.
    gate: Gate,
    clock: &'a Clock,
    detections: &'a [DetectionStage],
    photometries: &'a [PhotometryStage],
    red_cohorts: &'a [red_cohorts::Cohorts],
    scratch: &'a mut Scratch,
    bands: &'a Bands,
}

impl CountedFrame<'_> {
    /// Whether the result reports the frame.
    fn is_reported(&self) -> bool {
        self.gate.reports(self.counted.arrival.at)
    }

    /// The pixels of the frame.
    fn pixels(&self) -> u64 {
        frame_pixels(self.size)
    }

    /// The pixels with at least `runs` runs within the counting window that
    /// ends at the frame, under the readings psecheck applies.
    fn area_with(&self, runs: usize) -> FlashArea {
        self.stage
            .counter
            .flash_area_as_applied(runs, self.counted.arrival.window_from, self.bands)
    }

    /// The most pixels with at least `runs` runs under `readings` that one
    /// window of the size of `window` holds, and the place of the first such
    /// window in row order.
    fn densest_window(
        &mut self,
        runs: usize,
        readings: RunReadings,
        window: Window,
    ) -> (u32, Bounds) {
        let set = &mut self.scratch.set;
        set.fill(
            self.size.width,
            self.size.height,
            self.bands,
            self.stage
                .counter
                .has_runs(runs, self.counted.arrival.window_from, readings),
        );
        set.densest_window(window.width, window.height)
    }
}

/// The frame a limit of a rule set is applied at.
#[derive(Clone, Copy, Debug)]
struct Judged {
    at: FrameTime,
    number: FrameNumber,
    /// The oldest frame inside the counting window that ends at the frame.
    window_from: FrameNumber,
    /// The pixels of a frame.
    frame_pixels: u64,
    /// How many of the frame's transitions at the pixels over the flash
    /// limit are balanced, where the limit is one for luminance flashes.
    balanced: Option<BalancedTransitions>,
}

impl Judged {
    /// A failure of this one frame for a limit that is measured on the
    /// whole frame, with what the lenient readings do to it.
    fn failure(
        self,
        found: Found,
        area_pixels: u64,
        bounds: Bounds,
        lenient: LenientOutcome,
    ) -> Failure {
        found.failure(
            self.at,
            OverTheLimit {
                area_pixels,
                bounds,
                window: None,
            },
            self.frame_pixels,
            self.balanced,
            lenient,
        )
    }

    /// The rectangle around `area` when it is over `limit` on the whole
    /// frame.
    fn over(self, area: FlashArea, limit: AreaLimit) -> Option<Bounds> {
        area.bounds
            .filter(|_| limit.is_exceeded(area.pixels, self.frame_pixels))
    }
}

/// What a failure says at every frame of its span.
#[derive(Clone, Copy, Debug)]
struct Found {
    kind: FlashKind,
    clause: &'static str,
    limit: Limit,
    transitions: u32,
}

impl Found {
    /// A failure of the one frame at `at`, where `over` breaks the limit as
    /// a share of `region_pixels`, `balanced` of the frame's transitions in
    /// the flash area are balanced, and `lenient` says what the lenient
    /// readings do to it.
    fn failure(
        self,
        at: FrameTime,
        over: OverTheLimit,
        region_pixels: u64,
        balanced: Option<BalancedTransitions>,
        lenient: LenientOutcome,
    ) -> Failure {
        Failure {
            synchronized_red: false,
            kind: self.kind,
            clause: self.clause,
            limit: self.limit,
            start: at,
            end: at,
            transitions: self.transitions,
            area_pixels: over.area_pixels,
            region_pixels,
            bounds: over.bounds,
            window: over.window,
            focus: None,
            balanced_transitions: balanced,
            lenient,
        }
    }
}

/// The failures of one limit: the unbroken spans of frames in which it is
/// broken.
#[derive(Debug, Default)]
struct Spans {
    /// The failure that includes the newest judged frame.
    open: Option<Failure>,
    closed: Vec<Failure>,
}

impl Spans {
    /// Takes the failure of the next frame, or `None` when the limit holds
    /// there, and opens, extends or closes a span.
    fn track(&mut self, newest: Option<Failure>) {
        match (&mut self.open, newest) {
            (Some(open), Some(newest)) => open.extend_by(newest),
            (open, newest) => {
                self.closed.extend(open.take());
                *open = newest;
            }
        }
    }

    /// The failures in the order they began, each kept with its balanced
    /// transitions only once all of its frames are added up and they fill a
    /// box.
    fn into_failures(self, boxes: Boxes) -> impl Iterator<Item = Failure> {
        self.closed
            .into_iter()
            .chain(self.open)
            .map(move |mut failure| {
                failure.balanced_transitions = boxes.at_least_a_box(failure.balanced_transitions);
                failure
            })
    }
}

/// Which analysed frames a result reports: all of them, or those of a time
/// range. The frames of a range follow each other, so the first and the
/// last of them are enough to tell. The gate is applied where a frame's
/// finding is added to a failure or a warning, so a finding that waits for
/// later frames, as under the synchrony gate, is judged by its own frame.
#[derive(Clone, Copy, Debug)]
struct Gate {
    /// The frames skipped before the first analysed one.
    skipped: u64,
    /// Whether the analysis reports only a time range.
    limited: bool,
    /// The first frame reported, once it has been analysed.
    first: Option<FrameTime>,
    /// The position of the last frame reported, once a later frame has been
    /// analysed.
    last: Option<u64>,
}

impl Gate {
    const EVERY_FRAME: Self = Self {
        skipped: 0,
        limited: false,
        first: None,
        last: None,
    };

    /// Whether a finding of the frame `at` is reported.
    fn reports(self, at: FrameTime) -> bool {
        if !self.limited {
            return true;
        }
        self.first.is_some_and(|first| at.frame >= first.frame)
            && self.last.is_none_or(|last| at.frame <= last)
    }

    /// `failure`, when its frame is reported.
    fn pass(self, failure: Option<Failure>) -> Option<Failure> {
        failure.filter(|failure| self.reports(failure.start))
    }

    /// `at`, or the first frame reported when `at` is earlier, so that a
    /// time a result reports never lies before a time range.
    fn clip(self, at: FrameTime) -> FrameTime {
        match self.first {
            Some(first) if self.limited && at.frame < first.frame => first,
            _ => at,
        }
    }

    /// The position in the video of the frame the clock numbers `number`.
    fn position(self, number: FrameNumber) -> u64 {
        self.skipped + u64::from(number - 1)
    }

    /// Fails with [`AnalysisError::NoFrameInTheTimeRange`] when the analysis
    /// reports a time range and no frame of the video starts in it.
    fn found_a_frame(self) -> Result<(), AnalysisError> {
        if self.limited && self.first.is_none() {
            return Err(AnalysisError::NoFrameInTheTimeRange);
        }
        Ok(())
    }

    /// `pattern` with no onset earlier than the first frame reported.
    fn clip_onsets(self, mut pattern: PatternResult) -> PatternResult {
        for failure in &mut pattern.failures {
            failure.onset = self.clip(failure.onset);
        }
        pattern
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
    spans: Spans,
    counts: Counts,
    /// Indexes of the independent synchronized red readings selected.
    cohorts: Vec<usize>,
}

impl KindState {
    fn new(kind: FlashKind, clause: &'static str, counting: usize) -> Self {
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

/// One unbroken span of frames in which the flash area is over the area
/// limit of a rule set with a relaxed tier.
#[derive(Debug)]
struct TierUse {
    /// The warning the span draws when it breaks no limit of the tier, over
    /// the frames of the span that are reported.
    warning: Option<Warning>,
    /// The oldest transition within the counting window of the first frame.
    since: FrameTime,
    /// The latest transition of the flash area.
    until: FrameTime,
    /// Whether any frame of the span broke a limit of the tier.
    broke_a_limit: bool,
}

/// One unbroken span of frames in which the flash area is over the area
/// limit of a rule set with a relaxed tier, under a combination of lenient
/// readings: its flashing dates the same way as a [`TierUse`] does.
#[derive(Clone, Copy, Debug)]
struct LenientTierUse {
    since: Timestamp,
    until: Timestamp,
}

/// A combination of the lenient readings that change a relaxed tier: of the
/// direction, and of the date of flashing from a full ring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TierReadings {
    direction_never_expires: bool,
    from_the_oldest_run: bool,
}

impl TierReadings {
    /// The combinations other than the reading applied, in the order of
    /// [`TierState::lenient`].
    const LENIENT: [Self; 3] = [
        Self {
            direction_never_expires: true,
            from_the_oldest_run: false,
        },
        Self {
            direction_never_expires: false,
            from_the_oldest_run: true,
        },
        Self {
            direction_never_expires: true,
            from_the_oldest_run: true,
        },
    ];

    fn of(readings: Readings) -> Self {
        Self {
            direction_never_expires: readings.contains(LenientReading::DirectionNeverExpires),
            from_the_oldest_run: readings.contains(LenientReading::DurationFromTheOldestRun),
        }
    }

    fn pixels(self) -> RunReadings {
        RunReadings {
            direction_never_expires: self.direction_never_expires,
            leading_edges_apart: false,
        }
    }
}

/// Which limits of a relaxed tier one frame breaks under one combination of
/// readings.
#[derive(Clone, Copy, Debug, Default)]
struct TierBreaks {
    flashes: bool,
    strength: bool,
    duration: bool,
}

/// The relaxed tier of one rule set, with what was found so far.
#[derive(Debug)]
struct TierState {
    tier: RelaxedTier,
    strengths: RunStrengths,
    /// The use of the tier that includes the newest frame.
    open: Option<TierUse>,
    /// Whether the flash area was ever over the area limit, so that the tier
    /// decided.
    decided: bool,
    /// Whether a use of the tier was dated from the first frame of its
    /// first second, because a ring was full of runs of that second.
    dated_from_a_full_ring: bool,
    flashes: Spans,
    strength: Spans,
    duration: Spans,
    warnings: Vec<Warning>,
    /// The use of the tier that includes the newest frame under each
    /// combination of [`TierReadings::LENIENT`], in its order.
    lenient: [Option<LenientTierUse>; TierReadings::LENIENT.len()],
    /// The lenient readings the rule set evaluates.
    evaluated: Vec<LenientReading>,
}

impl TierState {
    fn new(
        tier: RelaxedTier,
        strength: StrengthLimit,
        pixels: usize,
        evaluated: Vec<LenientReading>,
    ) -> Self {
        Self {
            tier,
            strengths: RunStrengths::new(pixels, strength),
            open: None,
            decided: false,
            dated_from_a_full_ring: false,
            flashes: Spans::default(),
            strength: Spans::default(),
            duration: Spans::default(),
            warnings: Vec::new(),
            lenient: [None; TierReadings::LENIENT.len()],
            evaluated,
        }
    }

    /// Ends the use of the tier that the frame before was in. It draws a
    /// warning when it stayed within every limit.
    fn close(&mut self) {
        let passed = self.open.take().filter(|tier_use| !tier_use.broke_a_limit);
        self.warnings
            .extend(passed.and_then(|tier_use| tier_use.warning));
    }

    /// Takes `frame` into the tier. The stage of the luminance transitions
    /// of `rule` counted the frame, and `detection` is the index of the
    /// detection stage that found those transitions. Records how strong the
    /// runs of the frame's transitions are, then applies the tier.
    fn take_counted(&mut self, rule: &FlashRule, detection: usize, frame: &CountedFrame<'_>) {
        let Counted {
            number,
            arrival,
            has_transitions,
            area,
            balanced,
        } = frame.counted;
        let counter = &frame.stage.counter;
        // A rule set with a tier admits every transition, so the frame is
        // counted as it arrives: the detection stage and the clock still
        // hold it.
        let detection = &frame.detections[detection];
        if has_transitions {
            self.strengths.record(
                &frame.stage.admitted,
                &detection.origins,
                frame.photometries[detection.photometry].luminance.now(),
                counter,
                number,
                frame.bands,
            );
        }
        let newest = Judged {
            at: arrival.at,
            number,
            window_from: arrival.window_from,
            frame_pixels: frame.pixels(),
            balanced,
        };
        self.track(
            rule,
            counter,
            area,
            frame.clock,
            newest,
            frame.gate,
            frame.bands,
        );
    }

    /// Applies the tier to the newest frame: `counter` holds the runs of
    /// the luminance transitions of `rule`, `area` its flash area at the
    /// frame, and `clock` the frame times.
    ///
    /// The duration runs from the oldest transition within the counting
    /// window of the first frame over the area limit to the latest
    /// transition of the flash area while it stays over it, see
    /// `docs/adr/0086-a-relaxed-tier-measures-strength-and-duration-from-the-run-rings.md`.
    #[expect(
        clippy::too_many_arguments,
        reason = "one step with its inputs; a struct for them would be built for this call alone"
    )]
    fn track(
        &mut self,
        rule: &FlashRule,
        counter: &Counter,
        area: FlashArea,
        clock: &Clock,
        newest: Judged,
        gate: Gate,
        bands: &Bands,
    ) {
        let entry_runs = runs_over(rule.transition_limit());
        let Some(bounds) = newest.over(area, rule.area) else {
            self.close();
            for spans in [&mut self.flashes, &mut self.strength, &mut self.duration] {
                spans.track(None);
            }
            // A lenient reading has no more pixels over the limit.
            self.lenient = [None; TierReadings::LENIENT.len()];
            return;
        };
        self.decided = true;
        let window_from = newest.window_from;
        let flashing = self
            .strengths
            .measure(counter, entry_runs, window_from, newest.number);
        let tier_use = match &mut self.open {
            Some(tier_use) => tier_use,
            open @ None => {
                let since = counter
                    .flashing_since(entry_runs, window_from, RunReadings::default(), false)
                    .expect("the flash area has a pixel");
                self.dated_from_a_full_ring |= since.ring_was_full;
                open.insert(TierUse {
                    warning: None,
                    since: FrameTime {
                        frame: gate.position(since.frame),
                        timestamp: clock.timestamp_of(since.frame),
                    },
                    until: newest.at,
                    broke_a_limit: false,
                })
            }
        };
        if gate.reports(newest.at) {
            tier_use.warn(self.tier.clause, newest, area.pixels, bounds);
        }
        if flashing.run_started {
            tier_use.until = newest.at;
        }

        let found = |limit, transitions| Found {
            kind: FlashKind::Luminance,
            clause: self.tier.clause,
            limit,
            transitions,
        };
        let entry_transitions = rule.transition_limit() + 1;
        let fast = counter.flash_area(runs_over(self.tier.transition_limit()), window_from, bands);
        let too_fast = newest.over(fast, rule.area).map(|bounds| {
            let found = found(Limit::RelaxedFlashes, self.tier.transition_limit() + 1);
            newest.failure(found, fast.pixels, bounds, LenientOutcome::REMAINS)
        });
        let too_strong = newest.over(flashing.strong, rule.area).map(|bounds| {
            let found = found(Limit::RelaxedStrength, entry_transitions);
            newest.failure(
                found,
                flashing.strong.pixels,
                bounds,
                LenientOutcome::REMAINS,
            )
        });
        let (since, until) = (tier_use.since, tier_use.until);
        let too_long = clock
            .is_longer_apart(since.timestamp, until.timestamp, self.tier.longest)
            .then(|| {
                // A time range reports the times of its own frames only.
                let limit = Limit::RelaxedDuration {
                    since: gate.clip(since),
                    until: gate.clip(until),
                };
                newest.failure(
                    found(limit, entry_transitions),
                    area.pixels,
                    bounds,
                    LenientOutcome::REMAINS,
                )
            });
        tier_use.broke_a_limit |= too_fast.is_some() || too_strong.is_some() || too_long.is_some();
        let breaks = self.track_lenient(
            &LenientInputs {
                rule,
                counter,
                area,
                fast,
                strong: flashing.strong,
                run_started: flashing.run_started,
                run_started_without_pauses: flashing.run_started_without_pauses,
                clock,
                newest,
            },
            entry_runs,
        );
        let too_fast = self.with_lenient(too_fast, &breaks, |breaks| breaks.flashes);
        let too_strong = self.with_lenient(too_strong, &breaks, |breaks| breaks.strength);
        let too_long = self.with_lenient(too_long, &breaks, |breaks| breaks.duration);
        self.flashes.track(gate.pass(too_fast));
        self.strength.track(gate.pass(too_strong));
        self.duration.track(gate.pass(too_long));
    }

    /// The spans of the tier's failures, in the order of its limits, and its
    /// warnings, once every frame is tracked.
    ///
    /// When no use of the tier was dated from a full ring, the verdict does
    /// not rely on `relaxed-duration-from-the-start-of-the-second`, so the
    /// failures are read together without its lenient reading, even where
    /// it would change a use under the lenient reading of the direction.
    /// Without it, the direction is the only reading that changes the tier,
    /// and a failure is gone together exactly when that one alone removes it.
    fn into_spans(self) -> (Vec<Spans>, Vec<Warning>) {
        const _: () = assert!(
            TierReadings::LENIENT.len() == 3,
            "two readings change the tier: a third needs its own place here"
        );
        let mut spans = vec![self.flashes, self.strength, self.duration];
        if !self.dated_from_a_full_ring {
            let failures = spans
                .iter_mut()
                .flat_map(|spans| spans.closed.iter_mut().chain(spans.open.as_mut()));
            for failure in failures {
                failure.lenient.removed_together = failure
                    .lenient
                    .rests_on
                    .contains(LenientReading::DirectionNeverExpires);
            }
        }
        (spans, self.warnings)
    }

    /// Takes the newest frame, whose flash area is over the area limit, into
    /// the uses of the tier under each combination of
    /// [`TierReadings::LENIENT`], and says which limits it breaks under each.
    fn track_lenient(
        &mut self,
        inputs: &LenientInputs<'_>,
        entry_runs: usize,
    ) -> [TierBreaks; TierReadings::LENIENT.len()] {
        let &LenientInputs {
            rule,
            counter,
            area,
            fast,
            strong,
            run_started,
            run_started_without_pauses,
            clock,
            newest,
        } = inputs;
        let mut breaks = [TierBreaks::default(); TierReadings::LENIENT.len()];
        for (index, readings) in TierReadings::LENIENT.into_iter().enumerate() {
            let pixels = readings.pixels();
            let is_over = |area: FlashArea| {
                rule.area
                    .is_exceeded(area.pixels_under(pixels), newest.frame_pixels)
            };
            if !is_over(area) {
                self.lenient[index] = None;
                continue;
            }
            let tier_use = match &mut self.lenient[index] {
                Some(tier_use) => tier_use,
                open @ None => {
                    let since = counter
                        .flashing_since(
                            entry_runs,
                            newest.window_from,
                            pixels,
                            readings.from_the_oldest_run,
                        )
                        .expect("the flash area has a pixel");
                    open.insert(LenientTierUse {
                        since: clock.timestamp_of(since.frame),
                        until: newest.at.timestamp,
                    })
                }
            };
            let started = if readings.direction_never_expires {
                run_started_without_pauses
            } else {
                run_started
            };
            if started {
                tier_use.until = newest.at.timestamp;
            }
            breaks[index] = TierBreaks {
                flashes: is_over(fast),
                strength: is_over(strong),
                duration: clock.is_longer_apart(tier_use.since, tier_use.until, self.tier.longest),
            };
        }
        breaks
    }

    /// `failure` with what the lenient readings the rule set evaluates do to
    /// it. `limit` picks, from what [`TierState::track_lenient`] found under
    /// each combination of [`TierReadings::LENIENT`], whether the frame
    /// breaks the limit of the failure.
    fn with_lenient(
        &self,
        failure: Option<Failure>,
        breaks: &[TierBreaks; TierReadings::LENIENT.len()],
        limit: fn(TierBreaks) -> bool,
    ) -> Option<Failure> {
        let still_breaks = |readings: Readings| {
            let combination = TierReadings::of(readings);
            if combination == TierReadings::of(Readings::NONE) {
                return true;
            }
            let index = TierReadings::LENIENT
                .iter()
                .position(|&lenient| lenient == combination)
                .expect("every combination of the tier's readings");
            limit(breaks[index])
        };
        failure.map(|failure| Failure {
            lenient: LenientOutcome::of_frame(&self.evaluated, still_breaks),
            ..failure
        })
    }
}

impl TierUse {
    /// Takes the newest frame, which is reported, into the warning of the
    /// use, which it starts when it has none.
    fn warn(&mut self, clause: &'static str, newest: Judged, area_pixels: u64, bounds: Bounds) {
        let warning = self.warning.get_or_insert(Warning {
            kind: WarningKind::RelaxedTier,
            clause,
            start: newest.at,
            end: newest.at,
            area_pixels,
            region_pixels: newest.frame_pixels,
            bounds,
        });
        warning.end = newest.at;
        warning.area_pixels = warning.area_pixels.max(area_pixels);
        warning.bounds = warning.bounds.union(bounds);
    }
}

/// What the uses of a relaxed tier under lenient readings take from one
/// frame.
#[derive(Clone, Copy)]
struct LenientInputs<'a> {
    rule: &'a FlashRule,
    counter: &'a Counter,
    /// The pixels over the flash limit, which may use the tier.
    area: FlashArea,
    /// The pixels over the tier's flash limit.
    fast: FlashArea,
    /// The pixels over the flash limit with a strong run.
    strong: FlashArea,
    /// Whether a pixel over the flash limit started a run at this frame.
    run_started: bool,
    /// The same under the lenient reading of the direction, with the runs
    /// that count under it.
    run_started_without_pauses: bool,
    clock: &'a Clock,
    newest: Judged,
}

/// The scene changes of one rule set, with the failures found so far.
#[derive(Debug)]
struct SceneState {
    rule: SceneChangeRule,
    changes: SceneChanges,
    spans: Spans,
    counts: Counts,
    /// The most pixels of one scene change since the count last went over
    /// the limit, 0 while it is not over.
    largest: u64,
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
struct RuleState {
    rule_set: RuleSet,
    /// The place of the rule set in the selection, which orders the results.
    selection: usize,
    /// The photometric model its verdict is measured with.
    photometric_model: PhotometricModel,
    /// The rule set's numbers it measures with.
    numbers: Numbers,
    /// The level of light that decides between this state and the one of
    /// the same rule set with its other numbers, when the rule set has one
    /// for the content.
    decided_by: Option<DecidingLevel>,
    /// The index of the detection stage of its luminance transitions.
    detection: usize,
    /// The index of the detection stage of its red transitions.
    red_detection: usize,
    /// The window its area limit is measured in, or `None` for the whole
    /// frame.
    window: Option<Window>,
    /// An upper bound on concurrent flashing for rules that require it.
    small_bursts: Option<[SmallBursts; 2]>,
    /// Luminance flashes, then red flashes: the order of two failures that
    /// begin at the same frame.
    kinds: [KindState; 2],
    /// Takes the place of the flash limit for luminance flashes.
    tier: Option<TierState>,
    scene: Option<SceneState>,
    /// Its pattern rule with what was found, when the text has one.
    pattern: Option<PatternRuleState>,
    /// Its warning for extended flashing, when the text names it.
    extended: Option<ExtendedFlashingState>,
    /// The lenient readings it evaluates, each once, see
    /// `docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md`.
    evaluated: Vec<LenientReading>,
}

/// A level of light that decides which numbers a rule set's verdict is
/// measured with, see [`RuleSet::hdr_numbers_above_cd_m2`].
#[derive(Clone, Copy, Debug)]
struct DecidingLevel {
    /// The index of the photometry stage that watches it.
    photometry: usize,
    /// In units of 1/65,536 cd/m2.
    luminance: u32,
}

/// A flash area that breaks a rule set's limits at one frame.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct OverTheLimit {
    area_pixels: u64,
    bounds: Bounds,
    window: Option<Bounds>,
}

impl OverTheLimit {
    /// The largest area at one frame, with ties in window row order.
    fn combine(self, other: Self) -> Self {
        let position = |area: Self| area.window.map(|w| (w.top, w.left));
        let mut best = if other.area_pixels > self.area_pixels
            || (other.area_pixels == self.area_pixels && position(other) < position(self))
        {
            other
        } else {
            self
        };
        best.bounds = self.bounds.union(other.bounds);
        best
    }
}

impl RuleState {
    /// Collects each kind's timeline in kind order, closing its final frame.
    fn finish_counts(&mut self, end: Option<i64>, range_end: Option<i64>) -> Vec<CountStretch> {
        self.kinds
            .iter_mut()
            .map(|state| &mut state.counts)
            .chain(self.scene.iter_mut().map(|scene| &mut scene.counts))
            .flat_map(|counts| core::mem::take(counts).finish(end, range_end))
            .collect()
    }

    /// Whether the rule set's result comes from this state once the video
    /// has ended: always, unless a level of light decides between it and the
    /// state with the other numbers.
    fn gives_the_result(&self, photometries: &[PhotometryStage]) -> bool {
        self.decided_by.is_none_or(|level| {
            let exceeded = photometries[level.photometry].exceeded(level.luminance);
            exceeded == (self.numbers == Numbers::Hdr)
        })
    }

    /// Whether the state can no longer give the result, whatever frames
    /// follow: it measures with the numbers for SDR content, and a pixel
    /// already went above its level.
    fn ruled_out(&self, photometries: &[PhotometryStage]) -> bool {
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
    /// psecheck applies.
    fn lenient_flash_failure(
        &self,
        kind: FlashKind,
        area: FlashArea,
        runs: usize,
        frame: &mut CountedFrame<'_>,
    ) -> LenientOutcome {
        LenientOutcome::of_frame(&self.evaluated, |readings| {
            if kind == FlashKind::Red && readings.contains(LenientReading::NoRedRule) {
                return false;
            }
            let pixels = run_readings(readings);
            // The same pixels break the limit as under the reading applied.
            if area.pixels_under(pixels) == area.pixels {
                return true;
            }
            self.over_under(area, pixels, runs, frame)
        })
    }

    /// Whether the pixels of `area` that are over the limit under `pixels`
    /// break the area limit, where they are fewer than under the reading
    /// applied.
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
                let (densest, _) = frame.densest_window(runs, pixels, window);
                flash.area.is_exceeded(u64::from(densest), window.pixels())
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
        if self
            .small_bursts
            .as_ref()
            .is_some_and(|[luminance, red]| match kind {
                FlashKind::Luminance => luminance.covers(frame.counted.arrival.window_from),
                FlashKind::Red => red.covers(frame.counted.arrival.window_from),
            })
        {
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
                let (pixels, place) = frame.densest_window(runs, RunReadings::default(), window);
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

/// What a rule set does with a frame that one of its counting stages has
/// counted.
impl RuleState {
    /// Holds `frame` against the limits of every kind of flash whose
    /// counting stage counted it, and takes it into the rule set's failures,
    /// warnings and counts. `reads` says whether a kind reads that stage.
    fn take_counted(&mut self, frame: &mut CountedFrame<'_>, reads: impl Fn(&KindState) -> bool) {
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
        // Focus belongs to the first reported frame, which the still shows.
        // Why: docs/adr/0253-trace-focus-shows-the-first-reported-failing-frame.md.
        if let Some(failure) = &mut failure
            && self.rule_set.id == RuleSetId::Trace2024
            && self.kinds[kind_index].spans.open.is_none()
            && let Some(window) = self.window
        {
            let runs = self.runs_over_the_flash_limit();
            let (_, place) = frame.densest_window(runs, RunReadings::default(), window);
            failure.focus = Some(place);
        }
        self.kinds[kind_index].spans.track(failure);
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
        let Counted {
            arrival,
            area,
            balanced,
            ..
        } = frame.counted;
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
            LenientOutcome::of_frame(&self.evaluated, |readings| {
                !readings.contains(LenientReading::NoRedRule)
            }),
        );
        Some(simultaneous.with_synchronized_area(failure))
    }

    /// How many runs within the counting window put a pixel over the flash
    /// limit.
    fn runs_over_the_flash_limit(&self) -> usize {
        runs_over(self.rule_set.luminance_flash.transition_limit())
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
        while low < high {
            let middle = low + (high - low).div_ceil(2);
            let runs = usize::try_from(middle).expect("a count fits in usize");
            let area = frame.area_with(runs);
            if self.measure(kind, area, runs, frame).is_some() {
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
        // A warning rests on no lenient reading.
        let area = frame.area_with(runs);
        let near = self
            .measure(FlashKind::Luminance, area, runs, frame)
            .map(|over| Near {
                area_pixels: over.area_pixels,
                bounds: over.bounds,
            });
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
fn luminance_limits_asked(rule_set: &RuleSet) -> [u32; 2] {
    let flash_limit = rule_set.luminance_flash.transition_limit();
    let tier = rule_set
        .relaxed_tier
        .map_or(0, |tier| tier.transition_limit());
    let extended = rule_set
        .extended_flashing
        .map_or(0, ExtendedFlashing::near_limit);
    [flash_limit.max(tier), extended]
}

/// The warnings of a rule set in the order they begin: `tier_warnings`
/// and those of `extended`, whose last frame ends at `end` where the
/// analysis gives one. Where two begin at the same frame, the warning of the tier comes
/// first.
fn in_order(
    mut tier_warnings: Vec<Warning>,
    extended: Option<ExtendedFlashingState>,
    end: Option<i64>,
) -> Vec<Warning> {
    tier_warnings.extend(extended.into_iter().flat_map(|state| state.finish(end)));
    tier_warnings.sort_by_key(|warning| warning.start.frame);
    tier_warnings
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
fn runs_over(transition_limit: u32) -> usize {
    usize::try_from(transition_limit).expect("a count fits in usize") + 1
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
    red_cohorts: Vec<red_cohorts::Cohorts>,
    countings: Vec<CountingStage>,
    rules: Vec<RuleState>,
    /// The bands that conversion, photometry, detection and counting split
    /// the frame into, and the threads that work on them.
    bands: Bands,
    /// The boxes in which the transitions of a flash area are held against
    /// each other.
    boxes: Boxes,
    scratch: Scratch,
    /// The timestamps of every frame, when a rule set checks patterns.
    timeline: Option<Timeline>,
    patterns: Vec<PatternDetector>,
    /// The time range the analysis is limited to, when it is.
    limits: Option<Limits>,
    /// The frames whose findings are reported.
    gate: Gate,
    /// The staging plane the pattern detectors share.
    pattern_staging: Staging,
    /// The lengths of the lists of states and stages before the states that
    /// measure HDR content with the numbers for SDR content, while there are
    /// such states.
    before_sdr_numbers: Option<Lengths>,
    /// The end of the margin after the time range, once a frame after it
    /// ended the analysis: the newest frame lasts until then, as in a video
    /// that holds only the frames read
    /// (`docs/adr/0214-the-last-frame-lasts-as-long-as-the-file-says.md`).
    margin_end: Option<Timestamp>,
}

/// How many rule states and stages of each kind an analysis has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Lengths {
    rules: usize,
    detections: usize,
    red_detections: usize,
    red_cohorts: usize,
    countings: usize,
    patterns: usize,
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
    /// [`AnalysisError::HlgWithCinemaWhite`] when cinema-white P3 uses HLG.
    /// [`AnalysisError::TierOrSceneChangesNotOnTheWholeFrame`] when a
    /// selected rule set has a relaxed tier or a rule for scene changes
    /// together with an area limit in a window or an admission rule. None
    /// of [`RULE_SETS`](crate::RULE_SETS) has.
    pub fn new(
        rule_sets: &[RuleSet],
        viewing_condition: ViewingCondition,
        format: FrameFormat,
    ) -> Result<Self, AnalysisError> {
        let frame = frame_size(&format).map_err(AnalysisError::Format)?;
        // Code 11 does not establish an HLG display model. Refuse before
        // reserving detector state, see
        // docs/adr/0278-cinema-white-p3-keeps-independent-colour-tags.md.
        if format.colour.primaries == Primaries::P3Cinema && format.colour.transfer == Transfer::Hlg
        {
            return Err(AnalysisError::HlgWithCinemaWhite);
        }
        // The windows are counted in 32 bits. This is checked before any
        // stage reserves memory for the frame.
        if rule_sets.iter().any(measures_windows) && u32::try_from(frame_pixels(frame)).is_err() {
            return Err(AnalysisError::TooManyPixels);
        }
        if let Some(rule_set) = rule_sets.iter().find(|rule_set| {
            (rule_set.relaxed_tier.is_some() || rule_set.scene_change.is_some())
                && measures_windows(rule_set)
        }) {
            return Err(AnalysisError::TierOrSceneChangesNotOnTheWholeFrame(
                rule_set.id,
            ));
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
            red_cohorts: Vec::new(),
            countings: Vec::new(),
            rules: Vec::new(),
            bands: Bands::new(frame.width),
            boxes: Boxes::new(format.width, format.height),
            scratch: Scratch::default(),
            timeline: None,
            patterns: Vec::new(),
            limits: None,
            gate: Gate::EVERY_FRAME,
            pattern_staging: Staging::default(),
            before_sdr_numbers: None,
            margin_end: None,
        };
        // The band and the tile depend on the frame's size and the viewing
        // condition only, so one serves every detector.
        let band = Band::new(viewing_condition, format.width, format.height);
        let numbers = Numbers::of(format.colour.transfer);
        let mut held_to_sdr_numbers = Vec::new();
        for (selection, rule_set) in rule_sets.iter().enumerate() {
            let level = match (numbers, rule_set.hdr_numbers_above_cd_m2) {
                // A level above what 32 bits hold is above every luminance: saturating keeps
                // it so.
                (Numbers::Hdr, Some(level)) => {
                    Some(level.saturating_mul(LUMINANCE_UNITS_PER_CD_M2))
                }
                _ => None,
            };
            analyzer.add_rule_set(rule_set, selection, numbers, level, band, pixels);
            if let Some(level) = level {
                held_to_sdr_numbers.push((selection, rule_set, level));
            }
        }
        // Which numbers apply is known only once a pixel goes above the level or the video
        // ends, so such a rule set is also measured with its numbers for SDR content, see
        // docs/adr/0211-nhk-jba-holds-pq-and-hlg-content-up-to-200-cd-m2-to-the-sdr-numbers.md
        // Those states come last, and so do the stages only they read: once every level is
        // exceeded, they go by shortening each list to its length here.
        if !held_to_sdr_numbers.is_empty() {
            analyzer.before_sdr_numbers = Some(analyzer.lengths());
        }
        for (selection, rule_set, level) in held_to_sdr_numbers {
            analyzer.add_rule_set(rule_set, selection, Numbers::Sdr, Some(level), band, pixels);
        }
        analyzer.stand_in_for_merging_stages();
        Ok(analyzer)
    }

    /// Adds `rule_set`, the one at `selection` in the rule sets selected,
    /// measured with `numbers`, with the stages it reads, sharing those
    /// another rule set added before asked for. `level`, in
    /// units of 1/65,536 cd/m2, decides between this state and the one with
    /// the other numbers, when the rule set has one for the content. `band`
    /// serves every pattern detector.
    fn add_rule_set(
        &mut self,
        rule_set: &RuleSet,
        selection: usize,
        numbers: Numbers,
        level: Option<u32>,
        band: Band,
        pixels: usize,
    ) {
        let transfer = self.format.colour.transfer;
        let model = PhotometricModel::for_content(transfer, rule_set.sdr_video_display);
        let photometry = self.photometry_stage(model, pixels);
        let decided_by = level.map(|luminance| {
            self.photometries[photometry].watch(luminance);
            DecidingLevel {
                photometry,
                luminance,
            }
        });
        // A red flash is counted within the limits of the luminance
        // flash, see
        // docs/adr/0068-a-red-flash-rule-holds-what-differs-from-the-luminance-rule.md
        let rule = &rule_set.luminance_flash;
        let red_rule = &rule_set.red_flash;
        let critical_difference = rule.critical_difference_for(numbers);
        let detection = self.detection_stage(
            photometry,
            critical_difference,
            rule.lookback,
            rule.luminance_transition,
        );
        // A relaxed tier and scene changes ask how strong a transition
        // is.
        self.detections[detection].measures_origins |=
            rule_set.relaxed_tier.is_some() || rule_set.scene_change.is_some();
        let red_detection = self.red_detection_stage(
            photometry,
            red_rule.chromaticity_distance,
            rule.lookback,
            None,
        );
        let admission = AdmissionRule::of(rule, self.viewing_condition, &self.format);
        // Red flashes have no tier and no warning for extended flashing.
        let mut kinds = [
            (
                FlashKind::Luminance,
                rule.clause,
                Detection::Luminance(detection),
                luminance_limits_asked(rule_set),
            ),
            (
                FlashKind::Red,
                red_rule.clause,
                Detection::Red(red_detection),
                [rule.transition_limit(), 0],
            ),
        ]
        .map(|(kind, clause, detection, asked)| {
            let counting = self.counting_stage(
                detection,
                rule,
                asked,
                admission,
                rule_set.leading_edges_frames_apart(),
                pixels,
            );
            KindState::new(kind, clause, counting)
        });
        if let AdmissionRule::FinePattern(filter) = admission {
            kinds[1].cohorts = self.gradual_red_cohorts(photometry, rule_set, filter);
        }
        let evaluated: Vec<LenientReading> =
            rule_set.evaluated().map(|(_, reading)| reading).collect();
        let pattern = rule_set.pattern.map(|pattern| {
            let detector =
                self.pattern_detector_for(pattern, photometry, critical_difference, band, pixels);
            PatternRuleState::new(pattern, detector, evaluated.clone())
        });
        let window = window_of(rule.area.region, self.viewing_condition, &self.format);
        let region = window.map_or(frame_pixels(self.frame), Window::pixels);
        self.rules.push(RuleState {
            rule_set: *rule_set,
            small_bursts: SmallBursts::for_rule(rule, region),
            selection,
            photometric_model: model,
            numbers,
            decided_by,
            detection,
            red_detection,
            window,
            kinds,
            tier: rule_set.relaxed_tier.map(|tier| {
                let strength = tier.strength_for(numbers);
                TierState::new(tier, strength, pixels, evaluated.clone())
            }),
            scene: rule_set.scene_change.map(|rule| SceneState {
                rule,
                changes: SceneChanges::new(rule, rule.strength_for(numbers)),
                spans: Spans::default(),
                counts: Counts::default(),
                largest: 0,
            }),
            pattern,
            extended: rule_set
                .extended_flashing
                .map(|rule| ExtendedFlashingState::new(rule, region)),
            evaluated,
        });
    }

    /// Splits the work on each frame over `threads` threads, which the
    /// analysis starts and keeps until it is finished. An analysis started
    /// with [`Analyzer::new`] works on the calling thread alone, as one
    /// thread does here.
    ///
    /// The work of one frame waits for all of it to end, so `push` returns
    /// once the frame is analysed, as on one thread. Every result is the same
    /// for every number of threads.
    ///
    /// # Errors
    ///
    /// [`AnalysisError::ThreadsNotStarted`] when the system does not start
    /// the threads.
    pub fn with_threads(mut self, threads: NonZeroUsize) -> Result<Self, AnalysisError> {
        self.bands = Bands::with_threads(self.frame.width, threads)
            .map_err(|_| AnalysisError::ThreadsNotStarted)?;
        Ok(self)
    }

    /// How many rule states and stages of each kind the analysis has.
    fn lengths(&self) -> Lengths {
        Lengths {
            rules: self.rules.len(),
            detections: self.detections.len(),
            red_detections: self.red_detections.len(),
            red_cohorts: self.red_cohorts.len(),
            countings: self.countings.len(),
            patterns: self.patterns.len(),
        }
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
        self.rules.truncate(before.rules);
        self.detections.truncate(before.detections);
        self.red_detections.truncate(before.red_detections);
        self.red_cohorts.truncate(before.red_cohorts);
        self.countings.truncate(before.countings);
        self.patterns.truncate(before.patterns);
        self.before_sdr_numbers = None;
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
            levels: Vec::new(),
        });
        self.photometries.len() - 1
    }

    /// The index of the pattern detector `pattern` reads, which counts the
    /// pairs the rule asks about.
    fn pattern_detector_for(
        &mut self,
        pattern: PatternRule,
        photometry: usize,
        critical_difference: CriticalDifference,
        band: Band,
        pixels: usize,
    ) -> usize {
        let key = DetectorKey {
            photometry,
            critical_difference,
            least_pairs: pattern.stationary_pairs.min(pattern.changing_pairs),
            checkerboards_exempt: pattern.checkerboards_exempt,
            time_on_screen: pattern.time_on_screen,
        };
        let detector = self.pattern_detector(key, band, pixels);
        self.patterns[detector].ask_for(pattern.stationary_pairs);
        self.patterns[detector].ask_for(pattern.changing_pairs);
        detector
    }

    /// The index of the pattern detector with `key`, added when no rule set
    /// before asked for it.
    fn pattern_detector(&mut self, key: DetectorKey, band: Band, pixels: usize) -> usize {
        if let Some(index) = self.patterns.iter().position(|stage| stage.key == key) {
            return index;
        }
        let grey = GreyCodes::new(self.photometries[key.photometry].photometer.grey_levels());
        self.patterns.push(PatternDetector::new(
            key,
            band,
            self.frame.width,
            pixels,
            grey,
        ));
        self.patterns.len() - 1
    }

    /// The index of the detection stage for luminance transitions with these
    /// parameters, added when no rule set before asked for it.
    fn detection_stage(
        &mut self,
        photometry: usize,
        critical_difference: CriticalDifference,
        lookback: Interval,
        luminance_transition: LuminanceTransition,
    ) -> usize {
        if let Some(index) = self.detections.iter().position(|stage| {
            stage.photometry == photometry
                && stage.critical_difference == critical_difference
                && stage.lookback == lookback
                && stage.luminance_transition == luminance_transition
        }) {
            return index;
        }
        self.detections.push(DetectionStage {
            photometry,
            critical_difference,
            lookback,
            luminance_transition,
            extrema: Vec::new(),
            transitions: Vec::new(),
            measures_origins: false,
            origins: Vec::new(),
            any_transition: false,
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
        gradual: Option<GradualRed>,
    ) -> usize {
        let reading = gradual.as_ref().map(core::mem::discriminant);
        if let Some(index) = self.red_detections.iter().position(|stage| {
            stage.photometry == photometry
                && stage.distance == distance
                && stage.lookback == lookback
                && stage.gradual.as_ref().map(core::mem::discriminant) == reading
        }) {
            return index;
        }
        self.red_detections.push(RedDetectionStage {
            photometry,
            gradual,
            distance,
            lookback,
            transitions: Vec::new(),
            any_transition: false,
            against_black: false,
        });
        self.red_detections.len() - 1
    }

    /// The counts of the readings of gradual red changes that `rule_set`
    /// selects, each with a detection stage of its own.
    fn gradual_red_cohorts(
        &mut self,
        photometry: usize,
        rule_set: &RuleSet,
        filter: FinePatternFilter,
    ) -> Vec<usize> {
        let region = rule_set.luminance_flash.area.region;
        let window = window_of(region, self.viewing_condition, &self.format).unwrap_or(Window {
            width: self.format.width,
            height: self.format.height,
        });
        let red_rule = &rule_set.red_flash;
        // The order decides which reading's area a failure reports, see
        // docs/adr/0291-wcag-red-transitions-run-between-turning-points-of-the-red-share.md.
        let readings = [
            red_rule
                .single_channel_extrema
                .then(|| GradualRed::SingleChannel(Vec::new())),
            red_rule
                .red_share_extrema
                .then(|| GradualRed::RedShare(Vec::new())),
        ];
        readings
            .into_iter()
            .flatten()
            .map(|gradual| self.red_cohort(photometry, rule_set, filter, window, gradual))
            .collect()
    }

    fn red_cohort(
        &mut self,
        photometry: usize,
        rule_set: &RuleSet,
        filter: FinePatternFilter,
        window: Window,
        gradual: GradualRed,
    ) -> usize {
        let rule = &rule_set.luminance_flash;
        let detection = self.red_detection_stage(
            photometry,
            rule_set.red_flash.chromaticity_distance,
            rule.lookback,
            Some(gradual),
        );
        let settings = red_cohorts::Settings {
            detection,
            filter,
            limit: rule.area,
            window,
            cap: runs_over(rule.transition_limit()),
            merge_interval: rule.merge_interval,
        };
        if let Some(index) = self.red_cohorts.iter().position(|c| c.settings == settings) {
            return index;
        }
        self.red_cohorts.push(red_cohorts::Cohorts::new(settings));
        self.red_cohorts.len() - 1
    }

    /// The index of the counting stage that counts the transitions of
    /// `detection` within the limits of `rule` and under `admission`, in
    /// rings that can also tell when a pixel has more runs than each limit
    /// of `asked` above 0, added when no rule set before asked for it. With
    /// `leading_edges`, the rings also keep the close leading edges of that
    /// many frames.
    fn counting_stage(
        &mut self,
        detection: Detection,
        rule: &FlashRule,
        asked: [u32; 2],
        admission: AdmissionRule,
        leading_edges: Option<u32>,
        pixels: usize,
    ) -> usize {
        let transition_limit = rule.transition_limit();
        if let Some(index) = self.countings.iter().position(|stage| {
            stage.detection == detection
                && stage.transition_limit == transition_limit
                && stage.merge_interval == rule.merge_interval
                && stage.admission == admission
        }) {
            // The first places of a larger ring hold the same runs as a
            // smaller ring, so one ring serves every limit of every rule set
            // that counts here. The rings are still empty here.
            let stage = &mut self.countings[index];
            let mut changed = false;
            for limit in asked.into_iter().filter(|&limit| limit > 0) {
                if let Err(at) = stage.limits.binary_search(&limit) {
                    stage.limits.insert(at, limit);
                    changed = true;
                }
            }
            // The close leading edges change no count, so the rule sets
            // that read them share the stage with those that do not.
            if let Some(frames) = leading_edges {
                assert!(
                    stage.leading_edges.is_none_or(|stage| stage == frames),
                    "one number of frames between leading edges per stage"
                );
                changed |= stage.leading_edges.replace(frames).is_none();
            }
            if changed {
                stage.counter = Counter::new(
                    self.format.width,
                    pixels,
                    &stage.limits,
                    stage.leading_edges,
                );
            }
            return index;
        }
        let mut limits: Vec<u32> = core::iter::once(transition_limit)
            .chain(asked.into_iter().filter(|&limit| limit > 0))
            .collect();
        limits.sort_unstable();
        limits.dedup();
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
            counter: Counter::new(self.format.width, pixels, &limits, leading_edges),
            limits,
            leading_edges,
            stand_in: None,
        });
        self.countings.len() - 1
    }

    /// Lets a stage without a merge interval count in place of each stage
    /// that is the same apart from its merge interval. This runs once every
    /// stage is set up, so that it does not depend on the order of the rule
    /// sets.
    fn stand_in_for_merging_stages(&mut self) {
        let kept = self
            .before_sdr_numbers
            .map_or(self.countings.len(), |before| before.countings);
        for index in 0..self.countings.len() {
            let merging = &self.countings[index];
            // A stage that stays when the states with the numbers for SDR
            // content go never counts through one that goes with them.
            let candidates = if index < kept {
                &self.countings[..kept]
            } else {
                &self.countings[..]
            };
            let stand_in = candidates
                .iter()
                .position(|stage| stage.can_stand_in_for(merging));
            self.countings[index].stand_in = stand_in;
        }
    }

    /// The index of the counting stage that counts in place of the stage at
    /// `index`: the stand-in while it has one, else the stage itself.
    fn counting_for(&self, index: usize) -> usize {
        self.countings[index].stand_in.unwrap_or(index)
    }

    /// [`Self::counting_for`] of every counting stage, in their order.
    fn countings_for(&self) -> Vec<usize> {
        (0..self.countings.len())
            .map(|index| self.counting_for(index))
            .collect()
    }

    /// How many stages run per frame for the selected rule sets, after the
    /// frames pushed so far. A counting stage that counts through another
    /// one counts once it runs on its own, so the number can grow as frames
    /// arrive.
    #[must_use]
    pub fn stages(&self) -> Stages {
        let counting = |kind: fn(&Detection) -> bool| {
            self.countings
                .iter()
                .filter(|stage| stage.stand_in.is_none() && kind(&stage.detection))
                .count()
        };
        Stages {
            luminance: self.photometries.len(),
            detection: self.detections.len(),
            counting: counting(|detection| matches!(detection, Detection::Luminance(_))),
            red_detection: self.red_detections.len(),
            red_counting: counting(|detection| matches!(detection, Detection::Red(_)))
                + self.red_cohorts.len(),
        }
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
        self.measure(frame, number, keep_from);
        self.drop_the_sdr_numbers_once_exceeded();
        self.detect_transitions(number);
        let at = FrameTime {
            frame: position,
            timestamp: frame.timestamp(),
        };
        self.track_scene_changes(number, at);
        // Detection and counting work on bands of rows. Admission runs between them on the
        // whole frame, so a step that needs sums over the whole frame belongs there. The
        // photometry history still holds the frame before, which every lookback reaches.
        self.admit_transitions(number, at);
        self.count_runs(false);
        self.check_patterns(frame.timestamp());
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

    /// Adds frame `number` as the newest to the code values and to every
    /// photometry stage, dropping the frames older than `keep_from`. Then
    /// converts each row of `frame` to R'G'B' once, keeps the code values,
    /// and measures luminance and the saturated-red flag under every
    /// photometric model.
    fn measure(&mut self, frame: &Frame, number: FrameNumber, keep_from: FrameNumber) {
        self.code_values.start_frame(number, keep_from);
        for stage in &mut self.photometries {
            stage.start_frame(number, keep_from);
        }
        let width = frame.width();
        // A band is whole rows.
        self.bands.map(self.code_values.now_mut(), |first, band| {
            for (row, code_values) in (first / width..).zip(band.chunks_exact_mut(width)) {
                rgb_row_into(frame, row, code_values);
            }
        });
        let code_values = self.code_values.now();
        for stage in &mut self.photometries {
            stage.measure(code_values, &self.bands);
            stage.note_levels();
        }
    }

    /// Finds the luminance and the red transitions of the newest frame.
    fn detect_transitions(&mut self, number: FrameNumber) {
        for stage in &mut self.detections {
            let from = oldest_frame_compared(&self.clock, stage.lookback);
            let luminance = &self.photometries[stage.photometry].luminance;
            let now = luminance.now();
            if stage.luminance_transition == LuminanceTransition::AdjacentExtrema {
                // Every lookback reaches the frame before, so the history keeps it.
                let before = luminance.since(number - 1).next();
                stage.detect_extrema(before, now, &self.bands);
                continue;
            }
            let earlier: Vec<&[u32]> = luminance.since(from).collect();
            let earlier_band = |first: usize, pixels: usize| -> Vec<&[u32]> {
                earlier
                    .iter()
                    .map(|plane| &plane[first..][..pixels])
                    .collect()
            };
            let critical = stage.critical_difference;
            stage.transitions.resize(now.len(), None);
            let any_of_band = if stage.measures_origins {
                stage.origins.resize(now.len(), 0);
                self.bands.map_two(
                    &mut stage.transitions,
                    &mut stage.origins,
                    |first, transitions, origins| {
                        let pixels = transitions.len();
                        detect_with_origins(
                            &now[first..][..pixels],
                            &earlier_band(first, pixels),
                            critical,
                            transitions,
                            origins,
                        )
                    },
                )
            } else {
                self.bands
                    .map(&mut stage.transitions, |first, transitions| {
                        let pixels = transitions.len();
                        detect(
                            &now[first..][..pixels],
                            &earlier_band(first, pixels),
                            critical,
                            transitions,
                        )
                    })
            };
            stage.any_transition = any_of_band.contains(&true);
        }
        self.detect_red_transitions(number);
    }

    fn detect_red_transitions(&mut self, number: FrameNumber) {
        for stage in &mut self.red_detections {
            let from = oldest_frame_compared(&self.clock, stage.lookback);
            let photometry = &self.photometries[stage.photometry];
            let earlier: Vec<RedPlanes<'_>> = photometry
                .saturated_red
                .since(from)
                .zip(self.code_values.since(from))
                .map(|(saturated_red, code_values)| RedPlanes {
                    saturated_red,
                    code_values,
                })
                .collect();
            let now = RedPlanes {
                saturated_red: photometry.saturated_red.now(),
                code_values: self.code_values.now(),
            };
            let (photometer, distance) = (&photometry.photometer, stage.distance);
            stage.transitions.resize(now.saturated_red.len(), None);
            if let Some(gradual) = &mut stage.gradual {
                stage.any_transition = false;
                stage.transitions.fill(None);
                if let Some(before) = earlier.first() {
                    let found = match gradual {
                        GradualRed::SingleChannel(legs) => {
                            legs.resize(now.code_values.len(), red::ChannelLeg::default());
                            self.bands.map_two(
                                legs,
                                &mut stage.transitions,
                                |first, legs, transitions| {
                                    let pixels = legs.len();
                                    red::detect_single_channel(
                                        number,
                                        legs,
                                        before.band(first, pixels),
                                        now.band(first, pixels),
                                        photometer,
                                        distance,
                                        transitions,
                                    )
                                },
                            )
                        }
                        GradualRed::RedShare(states) => {
                            states.resize(now.code_values.len(), red::ShareExtrema::default());
                            self.bands.map_two(
                                states,
                                &mut stage.transitions,
                                |first, states, transitions| {
                                    let pixels = states.len();
                                    red::detect_share_extrema(
                                        number,
                                        states,
                                        before.band(first, pixels),
                                        now.band(first, pixels),
                                        photometer,
                                        distance,
                                        transitions,
                                    )
                                },
                            )
                        }
                    };
                    stage.any_transition = found.contains(&true);
                }
                continue;
            }
            let detected = self
                .bands
                .map(&mut stage.transitions, |first, transitions| {
                    let pixels = transitions.len();
                    let earlier: Vec<RedPlanes<'_>> = earlier
                        .iter()
                        .map(|planes| planes.band(first, pixels))
                        .collect();
                    red::detect(
                        now.band(first, pixels),
                        &earlier,
                        photometer,
                        distance,
                        transitions,
                    )
                });
            stage.any_transition = detected.iter().any(|of_band| of_band.any);
            stage.against_black |= detected.iter().any(|of_band| of_band.against_black);
        }
    }

    /// Counts the scene changes of frame `number`, shown at `at`, and opens,
    /// extends or closes the failures for them, for every rule set that
    /// limits scene changes.
    fn track_scene_changes(&mut self, number: FrameNumber, at: FrameTime) {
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
            let detection = &self.detections[rule.detection];
            let luminance = self.photometries[detection.photometry].luminance.now();
            // A frame without a transition is no scene change.
            let taking_part = detection.any_transition.then(|| {
                scene.changes.record(
                    &detection.transitions,
                    &detection.origins,
                    luminance,
                    newest.frame_pixels,
                    number,
                    newest.window_from,
                )
            });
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

    /// Bound motion over the source pictures of all transitions that can
    /// contribute to the sampled count. A qualified gradual excursion
    /// between extrema has no fixed lookback.
    fn bound_concurrent_area(&mut self, number: FrameNumber, window_from: FrameNumber) {
        let Some(before) = self.code_values.since(number - 1).next() else {
            return;
        };
        for rule in &mut self.rules {
            let Some(bursts) = &mut rule.small_bursts else {
                continue;
            };
            let detection = &self.detections[rule.detection];
            let changed = bursts[0].picture_changes(
                &self.bands,
                before,
                self.code_values.now(),
                self.photometries[detection.photometry].photometer.table(),
            );
            for (kind, bursts) in rule.kinds.iter().zip(bursts) {
                let stage = &self.countings[kind.counting];
                let stage = stage.stand_in.map_or(stage, |index| &self.countings[index]);
                // A no-transition arrival leaves the preceding admission plane in place.
                let admitted = if stage.waiting.is_some_and(|w| w.has_transitions) {
                    &stage.admitted[..]
                } else {
                    &[]
                };
                let bounded = kind.kind == FlashKind::Red
                    || detection.luminance_transition == LuminanceTransition::WithinLookback;
                let sampled = bounded
                    && !admitted.is_empty()
                    && self
                        .bands
                        .run(self.bands.of(admitted).collect(), |band| {
                            band.iter().any(Option::is_some)
                        })
                        .contains(&true);
                let sampled_from =
                    sampled.then(|| self.clock.oldest_within(detection.lookback, Edge::Inside));
                let gradual = !bounded && !admitted.is_empty() && {
                    let previous = self.photometries[detection.photometry]
                        .luminance
                        .since(number - 1)
                        .next()
                        .expect("the RGB predecessor has luminance");
                    let jobs = self
                        .bands
                        .of(admitted)
                        .zip(self.bands.of(&detection.extrema))
                        .zip(self.bands.of(previous))
                        .collect();
                    self.bands
                        .run(jobs, |((admitted, extrema), previous)| {
                            admitted.iter().zip(extrema).zip(previous).any(
                                |((transition, state), &old)| {
                                    transition.is_some() && state.origin() != old
                                },
                            )
                        })
                        .contains(&true)
                };
                let from = bursts.include_sources(number, window_from, sampled_from, gradual);
                bursts.observe(number, from, changed);
            }
        }
    }

    /// Hands the transitions of frame `number`, shown at `at`, to the
    /// admission rule of every counting stage that counts on its own.
    fn admit_transitions(&mut self, number: FrameNumber, at: FrameTime) {
        self.part_from_stand_ins(number);
        let window_from = self.clock.oldest_within(COUNTING_WINDOW, Edge::Outside);
        for cohort in &mut self.red_cohorts {
            cohort.advance(
                &self.red_detections[cohort.settings.detection],
                number,
                Arrival {
                    at,
                    window_from,
                    merge_from: cohort
                        .settings
                        .merge_interval
                        .map(|interval| self.clock.oldest_within(interval, Edge::Inside)),
                },
                self.frame,
                &mut self.scratch,
                &self.bands,
            );
        }
        for stage in &mut self.countings {
            if stage.stand_in.is_some() {
                continue;
            }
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
                &self.bands,
            );
        }
        self.bound_concurrent_area(number, window_from);
    }

    /// Lets every stage whose runs can merge from frame `number` on count on
    /// its own, from the runs its stand-in counted up to the frame before.
    /// A run of frame `number` can merge when an earlier frame is within the
    /// stage's merge interval.
    fn part_from_stand_ins(&mut self, number: FrameNumber) {
        for index in 0..self.countings.len() {
            let stage = &self.countings[index];
            let (Some(stand_in), Some(merge_interval)) = (stage.stand_in, stage.merge_interval)
            else {
                continue;
            };
            if self.clock.oldest_within(merge_interval, Edge::Inside) == number {
                continue;
            }
            let stand_in = &self.countings[stand_in];
            // A stage that merges fast flashes keeps no close leading edges.
            let counter = stand_in.counter.clone().without_leading_edges();
            let admitter = stand_in.admitter.clone();
            let stage = &mut self.countings[index];
            stage.counter = counter;
            stage.admitter = admitter;
            stage.stand_in = None;
        }
    }

    /// Counts the runs of every frame whose admission is decided, and has
    /// every rule set that reads the counting stage hold the frame against
    /// its limits, which opens, extends or closes its failures and warnings:
    /// [`RuleState::take_counted`]. Once the video has `ended`, every frame
    /// is decided.
    fn count_runs(&mut self, ended: bool) {
        let counting_for = self.countings_for();
        for (index, stage) in self.countings.iter_mut().enumerate() {
            while let Some(counted) = stage.count_next(
                ended,
                self.frame,
                &mut self.scratch,
                self.boxes,
                &self.bands,
            ) {
                let mut frame = CountedFrame {
                    counted,
                    stage,
                    size: self.frame,
                    gate: self.gate,
                    clock: &self.clock,
                    detections: &self.detections,
                    photometries: &self.photometries,
                    red_cohorts: &self.red_cohorts,
                    scratch: &mut self.scratch,
                    bands: &self.bands,
                };
                for rule in &mut self.rules {
                    rule.take_counted(&mut frame, |state| counting_for[state.counting] == index);
                }
            }
        }
    }

    /// Measures the patterns of the frame before, which ends where the frame
    /// at `timestamp` starts, then scans the newest frame for patterns.
    fn check_patterns(&mut self, timestamp: Timestamp) {
        if self.patterns.is_empty() {
            return;
        }
        let timeline = self
            .timeline
            .get_or_insert_with(|| Timeline::new(timestamp.time_base));
        timeline.push(timestamp.pts);
        let number = timeline.frames();
        for detector in &mut self.patterns {
            let history = &self.photometries[detector.key.photometry].luminance;
            let now = history.now();
            if history.since(number - 1).next() == Some(now) {
                detector.repeat(number, now);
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
        );
        for detector in &mut self.patterns {
            let luminance = self.photometries[detector.key.photometry].luminance.now();
            detector.scan(
                number,
                luminance,
                timeline,
                &self.bands,
                &mut self.pattern_staging,
            );
        }
    }

    /// Ends the video and gives the result per rule set. The last frame
    /// lasts as long as the time between the last two frames, or, once a
    /// frame after a time range's margin ended the analysis, until the end of
    /// that margin.
    ///
    /// # Errors
    ///
    /// [`AnalysisError::NoFrames`] when no frame was pushed.
    pub fn finish(self) -> Result<Analysis, AnalysisError> {
        self.finish_with(None)
    }

    /// Ends the video, whose last frame stops being shown at `end`, and gives
    /// the result per rule set. The last frame then lasts until `end`, where
    /// [`Self::finish`] lets it last as long as the time between the last two
    /// frames. An `end` at or before the last frame's start changes nothing,
    /// and nor does it once a frame after a time range's margin ended the
    /// analysis: the last frame then lasts until the end of that margin.
    ///
    /// # Errors
    ///
    /// Those of [`Self::finish`], and [`AnalysisError::TimeBaseChanged`] when
    /// `end` has another time base than the frames.
    pub fn finish_at(self, end: Timestamp) -> Result<Analysis, AnalysisError> {
        self.finish_with(Some(end))
    }

    /// Ends the newest frame at the end of the margin after the time range,
    /// when a frame after it ended the analysis, else at `stated`, when either
    /// lies after the newest frame's start. Gives that end in ticks of the
    /// frames' time base.
    fn end_last_frame(&mut self, stated: Option<Timestamp>) -> Result<Option<i64>, AnalysisError> {
        let Some(end) = self.margin_end.or(stated) else {
            return Ok(None);
        };
        let end = self
            .clock
            .end_of_newest(end)
            // The end belongs to the last frame analysed.
            .map_err(|_| AnalysisError::TimeBaseChanged {
                frame: self.gate.skipped + self.frames - 1,
            })?;
        if let (Some(timeline), Some(end)) = (self.timeline.as_mut(), end) {
            timeline.end_at(end);
        }
        Ok(end)
    }

    /// [`Self::finish_at`] with the end the video states, if it states one.
    #[expect(
        clippy::too_many_lines,
        reason = "finishes the shared stages once, then assembles each rule's findings and count timeline"
    )]
    fn finish_with(mut self, stated: Option<Timestamp>) -> Result<Analysis, AnalysisError> {
        if self.frames == 0 {
            return Err(AnalysisError::NoFrames);
        }
        let end = self.end_last_frame(stated)?;
        self.gate.found_a_frame()?;
        self.count_runs(true);
        let counting_for = self.countings_for();
        let frame_pixels = frame_pixels(self.frame);
        let timeline = self.timeline.as_ref();
        if let Some(timeline) = timeline {
            measure_patterns(
                &mut self.patterns,
                &mut self.rules,
                timeline,
                timeline.end_of_newest(),
                frame_pixels,
                self.gate,
                &self.bands,
            );
        }
        let patterns = &self.patterns;
        let countings = &self.countings;
        let red_detections = &self.red_detections;
        let transfer = self.format.colour.transfer;
        let viewing_condition = self.viewing_condition;
        let boxes = self.boxes;
        let photometries = &self.photometries;
        let mut rules = self.rules;
        rules.retain(|rule| rule.gives_the_result(photometries));
        // A state with the numbers for SDR content comes after every other.
        rules.sort_by_key(|rule| rule.selection);
        let results = rules
            .into_iter()
            .map(|mut rule| {
                let transition_counts = rule.finish_counts(
                    end,
                    self.limits
                        .and_then(|limits| limits.end_of_range())
                        .map(|end| end.pts),
                );
                let stages = || {
                    rule.kinds
                        .iter()
                        .map(|state| &countings[counting_for[state.counting]])
                };
                let mut seen = Seen {
                    transfer,
                    numbers: rule.numbers,
                    merged: stages().any(|stage| stage.counter.has_merged())
                        || rule
                            .kinds
                            .iter()
                            .flat_map(|kind| &kind.cohorts)
                            .any(|&index| self.red_cohorts[index].merged),
                    red_against_black: red_detections[rule.red_detection].against_black,
                    viewing_condition,
                    held_stripes: rule
                        .pattern
                        .as_ref()
                        .is_some_and(|state| state.held_stripes),
                    held_dots: rule.pattern.as_ref().is_some_and(|state| state.held_dots),
                    bounded_stripe_turn: rule
                        .pattern
                        .as_ref()
                        .is_some_and(|state| state.bounded_stripe_turn),
                    fine_pattern_dropped: stages().any(CountingStage::dropped_a_fine_pattern),
                    relaxed_tier: rule.tier.as_ref().is_some_and(|tier| tier.decided),
                    relaxed_duration_from_a_full_ring: rule
                        .tier
                        .as_ref()
                        .is_some_and(|tier| tier.dated_from_a_full_ring),
                    many_transitions_balanced: false,
                };
                // A pattern rule has a detector, so the frames pushed made the timeline.
                let pattern = rule.pattern.zip(timeline).map(|(state, timeline)| {
                    let band = patterns[state.detector].band();
                    finish_pattern(state, timeline, band, frame_pixels, self.gate)
                });
                let [luminance, red] = rule.kinds.map(|state| state.spans);
                let mut tier = rule.tier;
                if let Some(tier) = &mut tier {
                    tier.close();
                }
                let (tier_spans, tier_warnings) =
                    tier.map_or_else(Default::default, TierState::into_spans);
                let warnings = in_order(tier_warnings, rule.extended, end);
                let scene = rule.scene.map(|scene| scene.spans);
                let mut failures: Vec<Failure> = core::iter::once(luminance)
                    .chain(tier_spans)
                    .chain([red])
                    .chain(scene)
                    .flat_map(|spans| spans.into_failures(boxes))
                    .collect();
                // The sort keeps the order of the kinds and limits where two
                // failures begin at the same frame.
                failures.sort_by_key(|failure| failure.start.frame);
                seen.many_transitions_balanced = failures
                    .iter()
                    .any(|failure| failure.interpretations().next().is_some());
                let mut interpretations = listed_interpretations(&rule.rule_set, &seen);
                if failures.iter().any(|failure| failure.synchronized_red)
                    && interpretations.iter().any(|reading| {
                        matches!(
                            rule.rule_set.lenient_of(reading),
                            Lenient::Evaluated(LenientReading::LeadingEdgesFramesApart { .. })
                        )
                    })
                {
                    interpretations.push(crate::rule_set::SYNCHRONIZED_RED_PACING);
                }
                RuleSetResult {
                    rule_set: rule.rule_set,
                    verdict: verdict(&failures, pattern.as_ref()),
                    verdict_under_lenient_readings: verdict_under_lenient_readings(
                        &failures,
                        pattern.as_ref(),
                    ),
                    failures,
                    transition_counts,
                    warnings,
                    pattern,
                    photometric_model: rule.photometric_model,
                    numbers: rule.numbers,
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

/// Fail when a result holds any failure or pattern failure, else pass.
fn verdict(failures: &[Failure], pattern: Option<&PatternResult>) -> Verdict {
    if failures.is_empty() && pattern.is_none_or(|pattern| pattern.failures.is_empty()) {
        Verdict::Pass
    } else {
        Verdict::Fail
    }
}

/// Pass when every failure and pattern failure is gone under the lenient
/// readings evaluated together, else fail.
fn verdict_under_lenient_readings(
    failures: &[Failure],
    pattern: Option<&PatternResult>,
) -> Verdict {
    let remains = failures
        .iter()
        .map(|failure| failure.lenient)
        .chain(
            pattern
                .into_iter()
                .flat_map(|pattern| pattern.failures.iter().map(|failure| failure.lenient)),
        )
        .any(|lenient| !lenient.removed_together);
    if remains {
        Verdict::Fail
    } else {
        Verdict::Pass
    }
}

/// The pattern result of `state` once the video has ended, at the positions
/// in the video and with no onset before the first frame `gate` reports.
fn finish_pattern(
    state: PatternRuleState,
    timeline: &Timeline,
    band: &Band,
    frame_pixels: u64,
    gate: Gate,
) -> PatternResult {
    let found = state.finish(timeline, band, frame_pixels, |number| gate.position(number));
    gate.clip_onsets(found)
}

/// Measures the patterns of the frame each detector scanned last, which
/// ended at `end` in ticks of the timeline, and hands them to the rule sets
/// that read the detector, with whether `gate` reports the frame. The
/// pixels are measured on the threads of `bands`.
fn measure_patterns(
    detectors: &mut [PatternDetector],
    rules: &mut [RuleState],
    timeline: &Timeline,
    end: i128,
    frame_pixels: u64,
    gate: Gate,
    bands: &Bands,
) {
    for (index, detector) in detectors.iter_mut().enumerate() {
        let Some(measured) = detector.measure(end, timeline, bands) else {
            continue;
        };
        let reported = gate.reports(FrameTime {
            frame: gate.position(measured.number),
            timestamp: timeline.timestamp(measured.number),
        });
        for state in rules.iter_mut().filter_map(|rule| rule.pattern.as_mut()) {
            if state.detector == index {
                state.track(&measured, frame_pixels, reported);
            }
        }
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

/// What an analysis saw of the things an interpretation can depend on.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one fact about the video, and no two exclude each other"
)]
struct Seen {
    transfer: Transfer,
    /// The rule set's numbers the verdict is measured with.
    numbers: Numbers,
    /// Whether fast flashes merged at some pixel.
    merged: bool,
    /// Whether some pixel changed between a saturated red and black.
    red_against_black: bool,
    viewing_condition: ViewingCondition,
    /// Whether a transition was dropped as part of a fine, balanced pattern.
    fine_pattern_dropped: bool,
    held_stripes: bool,
    held_dots: bool,
    bounded_stripe_turn: bool,
    /// Whether flashing above the flash limit went to a relaxed tier.
    relaxed_tier: bool,
    /// Whether a relaxed tier dated flashing from the first frame of a
    /// second, for want of a pixel's first run in it.
    relaxed_duration_from_a_full_ring: bool,
    /// Whether some luminance flash failure has enough of its transitions
    /// balanced to name that motion counts as flashing.
    many_transitions_balanced: bool,
}

/// The interpretations of `rule_set` and of its pattern rule that a result
/// lists, for what the analysis `seen`.
fn listed_interpretations(rule_set: &RuleSet, seen: &Seen) -> Vec<Interpretation> {
    rule_set
        .all_interpretations()
        .filter(|interpretation| interpretation.relied_on.holds(seen))
        .copied()
        .collect()
}

impl ReliedOn {
    /// Whether a verdict relied on an interpretation with this condition.
    fn holds(self, seen: &Seen) -> bool {
        match self {
            Self::Always => true,
            Self::SrgbContent => seen.transfer == Transfer::Srgb,
            Self::SdrVideoContent => seen.transfer == Transfer::SdrVideo,
            Self::SdrContent => matches!(seen.transfer, Transfer::Srgb | Transfer::SdrVideo),
            Self::PqContent => seen.transfer == Transfer::Pq,
            Self::HlgContent => seen.transfer == Transfer::Hlg,
            Self::HdrContent => matches!(seen.transfer, Transfer::Pq | Transfer::Hlg),
            Self::SdrNumbers => seen.numbers == Numbers::Sdr,
            Self::HdrNumbers => seen.numbers == Numbers::Hdr,
            Self::FastFlashesMerged => seen.merged,
            Self::RedAgainstBlack => seen.red_against_black,
            Self::DefaultViewingCondition => !seen.viewing_condition.is_stated(),
            Self::StatedViewingCondition => seen.viewing_condition.is_stated(),
            Self::HeldStripes => seen.held_stripes,
            Self::HeldDots => seen.held_dots,
            Self::BoundedStripeTurn => seen.bounded_stripe_turn,
            Self::FinePatternDropped => seen.fine_pattern_dropped,
            Self::RelaxedTier => seen.relaxed_tier,
            Self::RelaxedDurationFromTheStartOfTheSecond => seen.relaxed_duration_from_a_full_ring,
            Self::ManyTransitionsBalanced => seen.many_transitions_balanced,
        }
    }
}
