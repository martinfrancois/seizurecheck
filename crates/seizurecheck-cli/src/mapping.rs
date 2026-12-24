//! From the analysis core's result to the report's input model.
//!
//! The rule sets, their names, limits, interpretations and evidence notes all come from the
//! core's data. A case the report has no place for, such as a limit that contradicts the rule
//! set or a region that does not fit its area limit, is a [`MappingError`], and the run gives no
//! verdict: a report that left it out would claim more than the analysis found. The matches on
//! the core's enums name every variant, so a variant the core adds stops the build here until it
//! is mapped
//! (`docs/adr/0148-the-mapping-matches-the-cores-enums-without-a-wildcard-arm.md`). The test at
//! the end of this file fails when the core's result gains a field, so that a new field is mapped
//! or deliberately left out, never lost. What the core does not say yet, and how the report
//! records that, is in `docs/adr/0110-the-report-says-where-the-cores-result-is-incomplete.md`.

use std::fmt;
use std::num::{NonZeroU32, NonZeroU64};

use seizurecheck_core::analysis::{
    Analysis, BalancedTransitions, Bounds, CountKind, Failure, FlashMap, FrameTime,
    LargestFlashArea, LenientOutcome, Limit, NotChecked, RedTransition, RuleSetResult, Verdict,
    Warning, WarningKind, Window,
};
use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use seizurecheck_core::frame::{FieldOrder, FrameFormat, TimeBase, Timestamp};
use seizurecheck_core::pattern::{
    PatternFailure, PatternKind, PatternResult, PatternWarning, PatternWarningKind, StripePeriod,
};
use seizurecheck_core::photometry::{
    HLG_PEAK_CD_M2, LUMINANCE_UNITS_PER_CD_M2, PQ_PEAK_CD_M2, PhotometricModel, SDR_WHITE_CD_M2,
};
use seizurecheck_core::rule_set::{
    AreaLimit, AreaTest, Comparison, ExtendedFlashing, Findings, FlashKind, Interval, Lenient,
    PatternRule, RULE_SETS, Region, RelaxedTier, RuleSet, SceneChangeRule,
};
use seizurecheck_core::time_range::Seconds;
use seizurecheck_core::viewing_condition::{
    DEFAULT_DISPLAY_HEIGHT, DEFAULT_DISPLAY_WIDTH,
    DEFAULT_FARTHEST_PATTERN_VIEWING_DISTANCE_CSS_PIXELS,
    DEFAULT_FARTHEST_PATTERN_VIEWING_DISTANCE_PICTURE_HEIGHTS,
    DEFAULT_PATTERN_VIEWING_DISTANCE_CSS_PIXELS,
    DEFAULT_PATTERN_VIEWING_DISTANCE_TENTHS_OF_PICTURE_HEIGHTS, LARGE_IN_VIEW_MICROSTERADIANS,
    Screen, ViewingCondition,
};
use seizurecheck_decode::{DroppedPictures, EmptyFrameSlots, Notes, StartTimecode, TimecodeSource};
use seizurecheck_report as report;

use crate::quantity;
use crate::timecode::{self, Counting};

/// The analysis gave something the report has no place for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappingError(String);

impl fmt::Display for MappingError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "the result of the analysis can't be put in a report: {}",
            self.0
        )
    }
}

impl std::error::Error for MappingError {}

fn error(what: impl Into<String>) -> MappingError {
    MappingError(what.into())
}

/// Turns timestamps into times from the start of the video.
#[derive(Debug, Clone, Copy)]
pub struct Clock {
    /// The timestamp of the first frame, which is time 0.
    pub first: Timestamp,
    /// The frame rate the frames hold and the timecode of the first frame, which give each time
    /// its frame and timecode.
    pub grid: Option<Grid>,
    /// How long one pass of a looping animated image lasts, which gives each time its pass.
    pub pass: Option<Seconds>,
}

impl Clock {
    /// The time from the first frame to `timestamp`, exact, at the frame shown at it: the frame
    /// that starts at it, up to the rounding of a stored time, or for the second field of an
    /// interlaced frame the frame it belongs to.
    pub fn time(self, timestamp: Timestamp) -> Result<report::Time, MappingError> {
        let seconds = self.seconds(timestamp)?;
        Ok(self.framed(seconds, self.grid.and_then(|grid| grid.showing(seconds))))
    }

    /// The time `seconds` from the first frame, at the frame a frame that starts at it is, as for
    /// [`Self::time`]: where a time range starts.
    pub fn starting(self, seconds: Seconds) -> report::Time {
        self.framed(seconds, self.grid.and_then(|grid| grid.showing(seconds)))
    }

    /// The time `seconds` from the first frame, at the frame shown at it: a time stated by the
    /// user, or the end of the video.
    pub fn at(self, seconds: Seconds) -> report::Time {
        self.framed(seconds, self.grid.and_then(|grid| grid.shown_at(seconds)))
    }

    fn framed(self, seconds: Seconds, frame: Option<u64>) -> report::Time {
        let time = length(seconds);
        let time = self
            .pass
            .map_or(time, |pass| time.in_a_loop_of(length(pass)));
        match (self.grid, frame) {
            (Some(grid), Some(frame)) => time.at_frame(frame, grid.timecode(frame)),
            _ => time,
        }
    }

    /// The time from the first frame to `timestamp`, exact, as the core counts time.
    pub fn seconds(self, timestamp: Timestamp) -> Result<Seconds, MappingError> {
        let ticks = self.ticks(timestamp)?;
        let numerator = ticks
            .checked_mul(u64::from(self.first.time_base.numerator()))
            .ok_or_else(|| error("a time is too large to write exactly"))?;
        Ok(Seconds::new(numerator, denominator(self.first.time_base)))
    }

    /// The ticks of the time base from the first frame to `timestamp`.
    fn ticks(self, timestamp: Timestamp) -> Result<u64, MappingError> {
        if timestamp.time_base != self.first.time_base {
            return Err(error(
                "a timestamp has another time base than the first frame",
            ));
        }
        timestamp
            .pts
            .checked_sub(self.first.pts)
            .and_then(|ticks| u64::try_from(ticks).ok())
            .ok_or_else(|| error("a timestamp lies before the first frame"))
    }

    /// The seconds from `since` to `until`, rounded once.
    fn seconds_between(self, since: Timestamp, until: Timestamp) -> Result<f64, MappingError> {
        let ticks = self
            .ticks(until)?
            .checked_sub(self.ticks(since)?)
            .ok_or_else(|| error("a duration ends before it starts"))?;
        let numerator = ticks
            .checked_mul(u64::from(self.first.time_base.numerator()))
            .ok_or_else(|| error("a duration is too long to write"))?;
        Ok(ratio(
            numerator,
            u64::from(self.first.time_base.denominator()),
        ))
    }
}

/// A length of `seconds`, which lies at no frame and in no pass.
fn length(seconds: Seconds) -> report::Time {
    report::Time::new(seconds.numerator(), seconds.denominator())
}

/// The frame rate the frames hold, which the report counts frames in, and how the file's
/// timecode counts on from its first frame. Why:
/// `docs/adr/0437-a-time-in-the-report-gives-its-frame-and-the-file-s-timecode.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Grid {
    /// The frames per second, `numerator / denominator`.
    numerator: u64,
    denominator: NonZeroU64,
    /// How the timecode counts, and the count of the first frame's label.
    timecode: Option<(Counting, u64)>,
}

impl Grid {
    /// The grid of the rate the frames hold, as the decoder found it, with the timecode `start`
    /// the file states for its first frame where that rate is one the timecode counts in. `None`
    /// when the frames hold no rate.
    pub fn of(notes: &Notes, start: Option<&StartTimecode>) -> Option<Self> {
        let rate = notes.frame_rate_held?;
        let (numerator, denominator) = (
            u64::from(rate.numerator),
            NonZeroU64::new(u64::from(rate.denominator))?,
        );
        Some(Self {
            numerator,
            denominator,
            timecode: start.and_then(|start| counted(&start.text, numerator, denominator.get())),
        })
    }

    /// How the timecode counts, when the file states one the grid counts in.
    pub fn counting(self) -> Option<Counting> {
        self.timecode.map(|(counting, _)| counting)
    }

    /// The frame shown `seconds` after the first, where a time up to a quarter of a frame
    /// duration before a slot names that slot: a stored time can be rounded down to a tick. The
    /// second field of an interlaced frame, half a frame duration after the frame starts, still
    /// names that frame.
    fn showing(self, seconds: Seconds) -> Option<u64> {
        let (above, below) = self.slots(seconds);
        u64::try_from((4 * above + below) / (4 * below)).ok()
    }

    /// The frame shown `seconds` after the first: the last one that starts at or before it.
    fn shown_at(self, seconds: Seconds) -> Option<u64> {
        let (above, below) = self.slots(seconds);
        u64::try_from(above / below).ok()
    }

    /// `seconds` in frame durations, as a fraction.
    fn slots(self, seconds: Seconds) -> (u128, u128) {
        (
            u128::from(seconds.numerator()) * u128::from(self.numerator),
            u128::from(seconds.denominator().get()) * u128::from(self.denominator.get()),
        )
    }

    /// The timecode of frame `frame`, when the file states a timecode the grid counts in.
    fn timecode(self, frame: u64) -> Option<report::Timecode> {
        self.timecode
            .map(|(counting, first)| counting.label(first.saturating_add(frame)))
    }
}

/// How the timecode `text` counts at `numerator / denominator` frames a second, and the count
/// of its label, when the label reads and the rate is one the timecode counts in.
fn counted(text: &str, numerator: u64, denominator: u64) -> Option<(Counting, u64)> {
    let label = timecode::parse(text)?;
    let counting = Counting::of(numerator, denominator, label.drop_frame())?;
    Some((counting, counting.count(label)?))
}

fn denominator(time_base: TimeBase) -> NonZeroU64 {
    NonZeroU64::new(u64::from(time_base.denominator()))
        .expect("a time base has a denominator above 0")
}

/// `numerator / denominator`, rounded once to the nearest `f64`.
fn ratio(numerator: u64, denominator: u64) -> f64 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "report values for reading; frame times, pixel counts and periods are far below \
                  2^53, where the conversion is exact"
    )]
    let (numerator, denominator) = (numerator as f64, denominator as f64);
    numerator / denominator
}

/// The rule sets the command offers, in seizurecheck's order: every rule set of the core, see
/// `docs/adr/0147-the-command-offers-every-rule-set-and-a-failure-names-its-limit.md`.
#[must_use]
pub fn offered_rule_sets() -> Vec<RuleSet> {
    RULE_SETS.to_vec()
}

/// One rule set's entry with what the summary and the still frames need besides it.
#[derive(Debug, Clone)]
pub struct Entry {
    /// The entry of the report.
    pub result: report::RuleSetResult,
    /// For each failure of `result`, in its order, the frame its still shows and the part of the
    /// frame to outline.
    pub stills: Vec<StillOf>,
}

/// The still frame of one failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StillOf {
    /// The failure's first frame.
    pub frame: FrameTime,
    /// The last failing sample, retained with the mapped failure's identity.
    pub end: FrameTime,
    /// The window or the area to outline.
    pub outline: Bounds,
}

/// The entries of the analysed rule sets, in the order of the analysis, each listing the
/// interpretations of the decoder after its own.
pub fn entries(
    analysis: &Analysis,
    clock: Clock,
    decoder: &[report::Interpretation],
    range_end: Option<Seconds>,
) -> Result<Vec<Entry>, MappingError> {
    analysis
        .results
        .iter()
        .map(|result| entry(result, analysis, clock, decoder, range_end))
        .collect()
}

/// The mapping of one rule set's result: what its failures, warnings and areas are measured
/// against.
struct Mapping<'a> {
    rule_set: &'a RuleSet,
    /// The core's result, which says which interpretations a failure rests on.
    result: &'a RuleSetResult,
    /// The decoder's interpretations, which can decide every failure.
    decoder: &'a [report::Interpretation],
    format: &'a FrameFormat,
    /// What the solid angle of a warning is measured under.
    viewing_condition: ViewingCondition,
    frame: NonZeroU32,
    clock: Clock,
}

fn entry(
    result: &RuleSetResult,
    analysis: &Analysis,
    clock: Clock,
    decoder: &[report::Interpretation],
    range_end: Option<Seconds>,
) -> Result<Entry, MappingError> {
    let rule_set = &result.rule_set;
    let mapping = Mapping {
        rule_set,
        result,
        decoder,
        format: &analysis.format,
        viewing_condition: analysis.viewing_condition,
        frame: frame_pixels(&analysis.format)?,
        clock,
    };
    let mut failures = Vec::new();
    let mut stills = Vec::new();
    for found in &result.failures {
        failures.push(mapping.failure(found)?);
        stills.push(StillOf {
            frame: found.start,
            end: found.end,
            outline: found.focus.or(found.window).unwrap_or(found.bounds),
        });
    }
    let transition_counts = transition_counts(result, clock, range_end)?;
    let largest_flash_areas = result
        .largest_flash_areas
        .as_deref()
        .map(|areas| mapping.largest_flash_areas(areas))
        .transpose()?;
    let mut warnings = result
        .warnings
        .iter()
        .map(|warning| mapping.warning(warning))
        .collect::<Result<Vec<_>, _>>()?;
    let pattern = mapping.pattern_findings(result)?;
    for (failure, still) in pattern.failures {
        failures.push(failure);
        stills.push(still);
    }
    warnings.extend(pattern.warnings);
    let interpretations = result
        .interpretations
        .iter()
        .map(|interpretation| report::Interpretation {
            id: interpretation.id.to_owned(),
            title: interpretation.summary.to_owned(),
            applied_reading: rule_set.applied_reading_of(interpretation).to_owned(),
            record: interpretation.record.to_owned(),
            lenient_reading: lenient_reading(rule_set.lenient_of(interpretation)),
            stricter_side: rule_set.takes_the_stricter_side(interpretation),
        })
        .chain(decoder.iter().cloned())
        .collect();
    let evidence = rule_set.red_flash.distance_evidence;
    let result = report::RuleSetResult {
        id: rule_set.id.as_str().to_owned(),
        name: rule_set.standard.to_owned(),
        short_name: rule_set.short_name.to_owned(),
        edition: rule_set.edition.to_owned(),
        kind: if rule_set.id.is_proposal() {
            report::RuleSetKind::Proposal
        } else {
            report::RuleSetKind::Standard
        },
        analysis_version: rule_set.analysis_version,
        verdict: verdict(result.verdict),
        verdict_under_lenient_readings: verdict(result.verdict_under_lenient_readings),
        failures,
        moving_flashes_elsewhere: result.moving_flashes_elsewhere,
        warnings,
        interpretations,
        transition_counts,
        largest_flash_areas,
        count_limits: count_limits(rule_set),
        transition_counts_scope: report::CountScope::WholeVideo,
        window: result.window.map(window_size).transpose()?,
        flash_map: result.flash_map.as_ref().map(flash_map).transpose()?,
        also_measured_with: Vec::new(),
        other_windows: result
            .other_windows
            .iter()
            .copied()
            .map(window_size)
            .collect::<Result<_, _>>()?,
        photometric_model: photometric_model(result.photometric_model),
        evidence_notes: vec![report::EvidenceNote {
            id: evidence.id.to_owned(),
            summary: evidence.summary.to_owned(),
            record: evidence.record.to_owned(),
        }],
        pattern_rule: rule_set.pattern.is_some(),
    };
    Ok(Entry { result, stills })
}

/// Where the counted transitions of a rule set lie, with a kind it counted none of left out.
fn flash_map(map: &FlashMap) -> Result<report::FlashMap, MappingError> {
    let length = |length| NonZeroU32::new(length).ok_or_else(|| error("a flash map without cells"));
    let counted = |counts: &Vec<u64>| {
        counts
            .iter()
            .any(|&count| count > 0)
            .then(|| counts.clone())
    };
    Ok(report::FlashMap {
        cell_pixels: length(map.cell_pixels)?,
        columns: length(map.columns)?,
        rows: length(map.rows)?,
        luminance_transitions: counted(&map.luminance),
        red_transitions: counted(&map.red),
    })
}

/// What the lenient readings do to one failure, in the report's fields.
struct LenientFields {
    rests_on_interpretation: bool,
    rests_on: Vec<String>,
    removed_under_lenient_readings: bool,
    lenient_readings_evaluated: Vec<String>,
    lenient_readings_not_evaluated: Vec<String>,
}

/// The identifiers of `interpretations`.
fn ids<'a>(
    interpretations: impl Iterator<Item = &'a seizurecheck_core::rule_set::Interpretation>,
) -> Vec<String> {
    interpretations
        .map(|interpretation| interpretation.id.to_owned())
        .collect()
}

fn verdict(verdict: Verdict) -> report::Verdict {
    match verdict {
        Verdict::Pass => report::Verdict::Pass,
        Verdict::Fail => report::Verdict::Fail,
    }
}

/// The class of an interpretation's lenient reading, as the report names it.
fn lenient_reading(lenient: Lenient) -> report::LenientReading {
    match lenient {
        Lenient::Evaluated(_) => report::LenientReading::Evaluated,
        Lenient::AppliedIsLenient => report::LenientReading::Applied,
        Lenient::NeedsASecondStage(_) => report::LenientReading::NotEvaluated,
        Lenient::NoLenientReading => report::LenientReading::None,
    }
}

/// Maps the measured whole-video timeline, including counts below the limit.
fn transition_counts(
    result: &RuleSetResult,
    clock: Clock,
    range_end: Option<Seconds>,
) -> Result<Vec<report::CountStretch>, MappingError> {
    result
        .transition_counts
        .iter()
        .map(|stretch| {
            Ok(report::CountStretch {
                kind: match stretch.kind {
                    CountKind::Luminance => report::FailureKind::LuminanceFlash,
                    CountKind::Red => report::FailureKind::RedFlash,
                    CountKind::SceneChange => report::FailureKind::SceneChange,
                },
                start: clock.time(stretch.start)?,
                until: stretch_until(clock, stretch.end, range_end)?,
                count: stretch.count,
                lower_bound: stretch.lower_bound,
            })
        })
        .collect()
}

/// Where a count stretch stops: the frame time where the next one starts, which names the same
/// frame as that start, or the requested end of the range, exact, when it comes first. The frame
/// shown at that end is still part of the stretch.
fn stretch_until(
    clock: Clock,
    end: Timestamp,
    range_end: Option<Seconds>,
) -> Result<report::Time, MappingError> {
    // The core's timestamp has frame-time-base precision. Clip at the exact requested end when
    // it falls between ticks.
    let seconds = clock.seconds(end)?;
    match range_end {
        Some(limit) if limit < seconds => Ok(clock.at(limit)),
        _ => clock.time(end),
    }
}

/// The count above which each kind fails and, for luminance flashes under a relaxed tier, the
/// count above which the tier applies. Red flashes have the limits of luminance flashes, with a
/// count of their own, and no tier.
fn count_limits(rule_set: &RuleSet) -> Vec<report::CountLimit> {
    let limit = rule_set.luminance_flash.transition_limit();
    let count_limit = |kind, limit, effect| report::CountLimit {
        kind,
        limit,
        effect,
    };
    let luminance = match rule_set.relaxed_tier {
        Some(tier) => vec![
            count_limit(
                report::FailureKind::LuminanceFlash,
                limit,
                report::CountEffect::RelaxedTier,
            ),
            count_limit(
                report::FailureKind::LuminanceFlash,
                tier.transition_limit(),
                report::CountEffect::Fails,
            ),
        ],
        None => vec![count_limit(
            report::FailureKind::LuminanceFlash,
            limit,
            report::CountEffect::Fails,
        )],
    };
    let red = count_limit(
        report::FailureKind::RedFlash,
        limit,
        report::CountEffect::Fails,
    );
    let scene = rule_set.scene_change.map(|scene| {
        count_limit(
            report::FailureKind::SceneChange,
            scene.run_limit,
            report::CountEffect::Fails,
        )
    });
    luminance.into_iter().chain([red]).chain(scene).collect()
}

/// A rule set's pattern failures, each with its still frame, and its pattern warnings.
struct PatternFindings {
    failures: Vec<(report::Failure, StillOf)>,
    warnings: Vec<report::Warning>,
}

impl Mapping<'_> {
    fn standard(&self) -> &'static str {
        self.rule_set.standard
    }

    /// The pattern failures, each with its still frame, and the pattern warnings. They come
    /// after the flash failures and warnings.
    fn pattern_findings(&self, result: &RuleSetResult) -> Result<PatternFindings, MappingError> {
        match (&self.rule_set.pattern, &result.pattern) {
            (Some(rule), Some(pattern)) => {
                let PatternResult {
                    failures, warnings, ..
                } = pattern;
                let failures = failures
                    .iter()
                    .map(|found| self.pattern_failure_with_still(rule, found))
                    .collect::<Result<_, _>>()?;
                let warnings = warnings
                    .iter()
                    .map(|warning| self.pattern_warning(rule, warning))
                    .collect::<Result<_, _>>()?;
                Ok(PatternFindings { failures, warnings })
            }
            (None, None) => Ok(PatternFindings {
                failures: Vec::new(),
                warnings: Vec::new(),
            }),
            (Some(_), None) | (None, Some(_)) => Err(error(format!(
                "the pattern result of {} does not fit whether its text has a pattern rule",
                self.standard()
            ))),
        }
    }

    fn pattern_failure_with_still(
        &self,
        rule: &PatternRule,
        found: &PatternFailure,
    ) -> Result<(report::Failure, StillOf), MappingError> {
        let still = StillOf {
            frame: found.start,
            end: found.end,
            outline: found.bounds,
        };
        Ok((self.pattern_failure(rule, found)?, still))
    }

    fn check_flash_limit_allowed(&self, failure: &Failure) -> Result<(), MappingError> {
        if failure.kind == FlashKind::Luminance
            && self
                .rule_set
                .relaxed_tier
                .is_some_and(|tier| failure.clause != tier.clause)
        {
            return Err(error(format!(
                "a luminance flash of {} fails the flash limit, which its relaxed tier \
                 takes the place of",
                self.standard()
            )));
        }
        Ok(())
    }

    /// The transitions that the flash that moves of `failure` may have in one
    /// second. A relaxed tier allows more, as long as it holds
    /// (`docs/adr/0600-a-flash-that-moves-uses-the-relaxed-tier-only-within-all-its-limits.md`).
    fn moving_flash_limit(&self, failure: &Failure) -> u32 {
        self.rule_set
            .relaxed_tier
            .map(|tier| tier.transition_limit())
            .filter(|&limit| failure.transitions > limit)
            .unwrap_or(self.rule_set.luminance_flash.transition_limit())
    }

    fn failure(&self, failure: &Failure) -> Result<report::Failure, MappingError> {
        let flash = &self.rule_set.luminance_flash;
        let transitions = |limit: u32| self.transitions(failure, limit);
        let (kind, limit, measurements, area) = match (failure.kind, failure.limit) {
            (FlashKind::Luminance | FlashKind::Red, Limit::Flashes) => {
                self.check_flash_limit_allowed(failure)?;
                (
                    flash_kind(failure.kind),
                    report::Limit::FlashLimit,
                    vec![transitions(flash.transition_limit())?],
                    self.flash_area(failure)?,
                )
            }
            (FlashKind::Luminance, Limit::RelaxedFlashes) => {
                let tier = self.tier()?;
                (
                    report::FailureKind::LuminanceFlash,
                    report::Limit::RelaxedFlashes,
                    vec![transitions(tier.transition_limit())?],
                    self.flash_area(failure)?,
                )
            }
            (FlashKind::Luminance, Limit::RelaxedStrength) => (
                report::FailureKind::LuminanceFlash,
                self.relaxed_strength()?,
                vec![transitions(flash.transition_limit())?],
                self.flash_area(failure)?,
            ),
            (FlashKind::Luminance, Limit::RelaxedDuration { since, until }) => (
                report::FailureKind::LuminanceFlash,
                report::Limit::RelaxedDuration {
                    first_transition: self.clock.time(since.timestamp)?,
                    last_transition: self.clock.time(until.timestamp)?,
                },
                vec![
                    transitions(flash.transition_limit())?,
                    self.duration(since, until)?,
                ],
                self.flash_area(failure)?,
            ),
            (FlashKind::Luminance, Limit::MovingFlashes) => (
                report::FailureKind::LuminanceFlash,
                report::Limit::MovingFlashes,
                vec![transitions(self.moving_flash_limit(failure))?],
                self.flash_area(failure)?,
            ),
            (FlashKind::Luminance, Limit::SceneChanges) => {
                let scene = self.scene()?;
                (
                    report::FailureKind::SceneChange,
                    report::Limit::SceneChanges,
                    vec![report::Measurement {
                        quantity: report::Quantity::SceneChangesInOneSecond,
                        ..self.transitions(failure, scene.run_limit)?
                    }],
                    self.whole_frame_area(&scene.area, failure.area_pixels, failure.region_pixels)?,
                )
            }
            (
                FlashKind::Red,
                Limit::RelaxedFlashes
                | Limit::RelaxedStrength
                | Limit::RelaxedDuration { .. }
                | Limit::SceneChanges
                | Limit::MovingFlashes,
            ) => {
                return Err(error(format!(
                    "a red flash of {} breaks a limit other than the flash limit, which red \
                     flashes alone have",
                    self.standard()
                )));
            }
        };
        let lenient = self.flash_lenient(failure);
        Ok(report::Failure {
            focus: failure.focus.map(placed_window).transpose()?,
            kind,
            clause: failure.clause.to_owned(),
            recommendation: false,
            rests_on_interpretation: lenient.rests_on_interpretation,
            rests_on: lenient.rests_on,
            removed_under_lenient_readings: lenient.removed_under_lenient_readings,
            lenient_readings_evaluated: lenient.lenient_readings_evaluated,
            lenient_readings_not_evaluated: lenient.lenient_readings_not_evaluated,
            limit,
            start: self.clock.time(failure.start.timestamp)?,
            end: self.clock.time(failure.end.timestamp)?,
            measurements,
            area,
            interpretations: interpretations(failure),
            pattern: None,
            red_transition: failure.red_transition.map(red_transition).transpose()?,
            balanced_transitions: failure
                .balanced_transitions
                .map(|balanced| self.balanced_transitions(balanced))
                .transpose()?,
            found_in: None,
            measured_with: None,
        })
    }

    /// How many of a failure's transitions are balanced.
    fn balanced_transitions(
        &self,
        balanced: BalancedTransitions,
    ) -> Result<report::BalancedTransitions, MappingError> {
        NonZeroU64::new(balanced.transitions)
            .and_then(|transitions| {
                report::BalancedTransitions::new(transitions, balanced.balanced)
            })
            .ok_or_else(|| {
                error(format!(
                    "a failure of {} gives balanced transitions without a transition, or more \
                     of them than it has transitions",
                    self.standard()
                ))
            })
    }

    /// The strength limit of the relaxed tier in the numbers the verdict was measured with.
    fn relaxed_strength(&self) -> Result<report::Limit, MappingError> {
        let strength = self.tier()?.strength_for(self.result.numbers);
        Ok(report::Limit::RelaxedStrength {
            change_cd_m2: strength.change_cd_m2,
            comparison: comparison(strength.comparison),
            darker_state_share: strength
                .bright_state_share
                .map(|share| report::DarkerStateShare {
                    from_cd_m2: share.darker_state_from_cd_m2,
                    numerator: share.numerator,
                    denominator: share.denominator,
                }),
        })
    }

    /// How long flashing under the relaxed tier lasted, from the transition `since` to the
    /// transition `until`, against the tier's longest. The two times are exact, so the duration
    /// is no lower bound, and it must break the limit.
    fn duration(
        &self,
        since: FrameTime,
        until: FrameTime,
    ) -> Result<report::Measurement, MappingError> {
        let lasted = self
            .clock
            .seconds_between(since.timestamp, until.timestamp)?;
        let longest = seconds(self.tier()?.longest);
        if lasted <= longest {
            return Err(error(format!(
                "a failure of {} lasted {lasted} s, within the relaxed tier's {longest} s",
                self.standard()
            )));
        }
        Ok(report::Measurement {
            quantity: report::Quantity::DurationSeconds,
            measured: number("duration", lasted)?,
            lower_bound: false,
            limit: number("duration limit", longest)?,
            comparison: report::Comparison::MoreThan,
        })
    }

    /// The highest count of a failure against `limit`, which it must break.
    fn transitions(
        &self,
        failure: &Failure,
        limit: u32,
    ) -> Result<report::Measurement, MappingError> {
        let transitions = failure.transitions;
        if transitions <= limit {
            return Err(error(format!(
                "a failure of {} counts {transitions}, within the limit of {limit}",
                self.standard()
            )));
        }
        Ok(report::Measurement {
            quantity: report::Quantity::TransitionsInOneSecond,
            measured: number("transition count", f64::from(transitions))?,
            lower_bound: failure.transitions_lower_bound,
            limit: number("transition limit", f64::from(limit))?,
            comparison: report::Comparison::MoreThan,
        })
    }

    fn tier(&self) -> Result<RelaxedTier, MappingError> {
        self.rule_set.relaxed_tier.ok_or_else(|| {
            error(format!(
                "a failure of {} breaks a relaxed tier the rule set does not have",
                self.standard()
            ))
        })
    }

    fn extended_flashing(&self) -> Result<ExtendedFlashing, MappingError> {
        self.rule_set.extended_flashing.ok_or_else(|| {
            error(format!(
                "a warning of {} is for extended flashing, which the rule set does not name",
                self.standard()
            ))
        })
    }

    fn scene(&self) -> Result<SceneChangeRule, MappingError> {
        self.rule_set.scene_change.ok_or_else(|| {
            error(format!(
                "a failure of {} breaks a limit on scene changes the rule set does not have",
                self.standard()
            ))
        })
    }

    /// The flash area of a failure against the rule set's area limit.
    fn flash_area(&self, failure: &Failure) -> Result<report::Area, MappingError> {
        let flash = &self.rule_set.luminance_flash;
        match flash.area_test() {
            // The area limit was spent on each transition, so the flash area is the frame's share
            // and any pixel over the count fails.
            AreaTest::EachTransition => Ok(report::Area::whole_frame(
                self.pixels(failure.area_pixels, u64::from(self.frame.get()))?,
                self.frame,
                number("area limit", 0.0)?,
                report::Comparison::MoreThan,
            )),
            AreaTest::FlashArea => {
                match (flash.area.region, self.measured_in(failure), failure.window) {
                    (Region::WholeFrame, None, None) if self.result.window.is_none() => self
                        .whole_frame_area(&flash.area, failure.area_pixels, failure.region_pixels),
                    (Region::Window { .. }, Some(whole), Some(placed)) => {
                        Ok(report::Area::part_of_window(
                            self.pixels(failure.area_pixels, whole.pixels())?,
                            placed_window(placed)?,
                            window_size(whole)?,
                            field_share(&flash.area, whole)?,
                            comparison(flash.area.comparison),
                        ))
                    }
                    (Region::WholeFrame | Region::Window { .. }, _, _) => Err(error(format!(
                        "a failure of {} gives a region that does not fit the rule set's area limit",
                        self.standard()
                    ))),
                }
            }
        }
    }

    /// The window that held the flash area. Two fields on a stated screen can round to
    /// the same number of pixels, so also match the window's size inside the frame.
    /// Where both match, both windows cover the same pixels with the same limit and
    /// the first wins the tie as it does when the core joins the two results.
    fn measured_in(&self, failure: &Failure) -> Option<Window> {
        let placed = failure.window?;
        let width = placed.right.checked_sub(placed.left)?;
        let height = placed.bottom.checked_sub(placed.top)?;
        self.result
            .window
            .into_iter()
            .chain(self.result.other_windows.iter().copied())
            .find(|window| {
                window.field_pixels() == failure.region_pixels
                    && window.width.min(self.format.width) == width
                    && window.height.min(self.format.height) == height
            })
    }

    /// The largest flash areas within the area limit, one per kind of flash.
    fn largest_flash_areas(
        &self,
        areas: &[LargestFlashArea],
    ) -> Result<Vec<report::LargestFlashArea>, MappingError> {
        areas
            .iter()
            .map(|largest| {
                Ok(report::LargestFlashArea {
                    kind: match largest.kind {
                        FlashKind::Luminance => report::FailureKind::LuminanceFlash,
                        FlashKind::Red => report::FailureKind::RedFlash,
                    },
                    at: self.clock.time(largest.at.timestamp)?,
                    area: self.whole_frame_area(
                        &self.rule_set.luminance_flash.area,
                        largest.area_pixels,
                        largest.region_pixels,
                    )?,
                })
            })
            .collect()
    }

    /// An area on the whole frame against `limit`, whose region must be the whole frame.
    fn whole_frame_area(
        &self,
        limit: &AreaLimit,
        pixels: u64,
        region_pixels: u64,
    ) -> Result<report::Area, MappingError> {
        let frame = u64::from(self.frame.get());
        match limit.region {
            Region::WholeFrame if region_pixels == frame => Ok(report::Area::whole_frame(
                self.pixels(pixels, frame)?,
                self.frame,
                share(limit)?,
                comparison(limit.comparison),
            )),
            Region::WholeFrame | Region::Window { .. } => Err(error(format!(
                "a finding of {} gives a region that does not fit the whole frame its limit is a \
                 share of",
                self.standard()
            ))),
        }
    }

    /// `pixels` as the report counts them, at most `region_pixels`.
    fn pixels(&self, pixels: u64, region_pixels: u64) -> Result<u32, MappingError> {
        if pixels > region_pixels {
            return Err(error(format!(
                "a finding of {} has an area larger than its region",
                self.standard()
            )));
        }
        u32::try_from(pixels).map_err(|_| error("an area has too many pixels for the report"))
    }

    fn warning(&self, warning: &Warning) -> Result<report::Warning, MappingError> {
        let (kind, area) = match warning.kind {
            WarningKind::RelaxedTier => {
                self.tier()?;
                (
                    report::WarningKind::RelaxedTier,
                    self.whole_frame_area(
                        &self.rule_set.luminance_flash.area,
                        warning.area_pixels,
                        warning.region_pixels,
                    )?,
                )
            }
            WarningKind::ExtendedFlashing => {
                self.extended_flashing()?;
                (
                    report::WarningKind::ExtendedFlashing,
                    self.whole_frame_area(
                        &self.rule_set.luminance_flash.area,
                        warning.area_pixels,
                        warning.region_pixels,
                    )?,
                )
            }
            WarningKind::MovingFlash => (
                report::WarningKind::MovingFlash,
                self.whole_frame_area(
                    &self.rule_set.luminance_flash.moving_flash_area(),
                    warning.area_pixels,
                    warning.region_pixels,
                )?,
            ),
            WarningKind::LargeInView => (
                report::WarningKind::LargeInView,
                self.whole_frame_area(
                    &self.rule_set.luminance_flash.area,
                    warning.area_pixels,
                    warning.region_pixels,
                )?,
            ),
        };
        let solid_angle = (warning.kind == WarningKind::LargeInView)
            .then(|| self.solid_angle(warning.area_pixels))
            .transpose()?;
        Ok(report::Warning {
            kind,
            clause: warning.clause.to_owned(),
            start: self.clock.time(warning.start.timestamp)?,
            end: self.clock.time(warning.end.timestamp)?,
            area,
            interpretations: Vec::new(),
            uncounted: None,
            solid_angle,
            found_in: None,
            measured_with: None,
        })
    }

    /// How much of the view `pixels` cover, against what is large in it.
    fn solid_angle(&self, pixels: u64) -> Result<report::SolidAngle, MappingError> {
        let microsteradians =
            self.viewing_condition
                .microsteradians(pixels, self.format.width, self.format.height);
        // Every screen and distance a person states gives far less than 2^32.
        let whole = u32::try_from(microsteradians).unwrap_or(u32::MAX);
        let steradians = |value: u32| number("solid angle", f64::from(value) / 1_000_000.0);
        Ok(report::SolidAngle {
            steradians: steradians(whole)?,
            limit_steradians: steradians(LARGE_IN_VIEW_MICROSTERADIANS)?,
        })
    }

    fn flash_lenient(&self, failure: &Failure) -> LenientFields {
        self.lenient(
            failure.lenient,
            self.result.evaluated_for_flash(failure),
            self.result.not_evaluated_for_flash(failure),
        )
    }

    /// What the lenient readings do to a failure of `kind` with the outcome `outcome`, in the
    /// report's fields. The decoder's interpretations can decide every failure, and seizurecheck
    /// evaluates none of their lenient readings.
    fn lenient<'r>(
        &self,
        outcome: LenientOutcome,
        evaluated: impl Iterator<Item = &'r seizurecheck_core::rule_set::Interpretation>,
        unevaluated: impl Iterator<Item = &'r seizurecheck_core::rule_set::Interpretation>,
    ) -> LenientFields {
        let rests_on = ids(self.result.rests_on(outcome));
        let not_evaluated = ids(unevaluated)
            .into_iter()
            .chain(
                self.decoder
                    .iter()
                    .filter(|interpretation| {
                        interpretation.lenient_reading == report::LenientReading::NotEvaluated
                    })
                    .map(|interpretation| interpretation.id.clone()),
            )
            .collect();
        LenientFields {
            rests_on_interpretation: !rests_on.is_empty(),
            rests_on,
            removed_under_lenient_readings: outcome.removed_together,
            lenient_readings_evaluated: ids(evaluated),
            lenient_readings_not_evaluated: not_evaluated,
        }
    }

    fn pattern_failure(
        &self,
        rule: &PatternRule,
        failure: &PatternFailure,
    ) -> Result<report::Failure, MappingError> {
        let (kind, pairs, area_limit) = match failure.kind {
            PatternKind::Stationary => (
                report::FailureKind::StationaryPattern,
                rule.stationary_pairs,
                rule.stationary_area,
            ),
            PatternKind::Changing => (
                report::FailureKind::ChangingPattern,
                rule.changing_pairs,
                rule.changing_area,
            ),
        };
        if failure.limit != area_limit || u32::from(pairs) > failure.pairs {
            return Err(error(format!(
                "a pattern failure of {} gives another limit than its rule, or fewer stripe pairs \
                 than count",
                self.standard()
            )));
        }
        let area =
            self.whole_frame_area(&area_limit, failure.area_pixels, failure.region_pixels)?;
        let even_pixels = self.pixels(failure.even_pixels, failure.area_pixels)?;
        let lenient = self.lenient(
            failure.lenient,
            self.result.evaluated_for(Findings::PATTERNS),
            self.result.not_evaluated_for(Findings::PATTERNS),
        );
        Ok(report::Failure {
            focus: None,
            kind,
            clause: failure.clause.to_owned(),
            recommendation: failure.recommendation,
            rests_on_interpretation: lenient.rests_on_interpretation,
            rests_on: lenient.rests_on,
            removed_under_lenient_readings: lenient.removed_under_lenient_readings,
            lenient_readings_evaluated: lenient.lenient_readings_evaluated,
            lenient_readings_not_evaluated: lenient.lenient_readings_not_evaluated,
            limit: report::Limit::PatternArea,
            start: self.clock.time(failure.start.timestamp)?,
            end: self.clock.time(failure.end.timestamp)?,
            measurements: vec![report::Measurement {
                quantity: report::Quantity::StripePairs,
                measured: number("stripe pair count", f64::from(failure.pairs))?,
                // The most pairs of a pixel, counted to the end.
                lower_bound: false,
                limit: number("stripe pair limit", f64::from(pairs))?,
                comparison: report::Comparison::AtLeast,
            }],
            area,
            interpretations: Vec::new(),
            pattern: Some(report::PatternFound {
                onset: self.clock.time(failure.onset.timestamp)?,
                shortest_period: stripe_period(failure.shortest_period)?,
                longest_period: stripe_period(failure.longest_period)?,
                even_pixels,
            }),
            red_transition: None,
            balanced_transitions: None,
            found_in: None,
            measured_with: None,
        })
    }

    fn pattern_warning(
        &self,
        rule: &PatternRule,
        warning: &PatternWarning,
    ) -> Result<report::Warning, MappingError> {
        let kind = match warning.kind {
            PatternWarningKind::PatternsAddUp => report::WarningKind::PatternsAddUp,
            PatternWarningKind::UncountedPattern => report::WarningKind::UncountedPattern,
            PatternWarningKind::FlowingPattern => report::WarningKind::FlowingPattern,
            PatternWarningKind::ShortPattern => report::WarningKind::ShortPattern,
        };
        let uncounted = match warning.kind {
            PatternWarningKind::UncountedPattern => Some(report::UncountedPixels {
                incoherent_pixels: self.pixels(warning.incoherent_pixels, warning.area_pixels)?,
                checkerboard_pixels: self
                    .pixels(warning.two_directional_pixels, warning.area_pixels)?,
            }),
            PatternWarningKind::PatternsAddUp
            | PatternWarningKind::FlowingPattern
            | PatternWarningKind::ShortPattern => {
                if warning.incoherent_pixels != 0 || warning.two_directional_pixels != 0 {
                    return Err(error(format!(
                        "a pattern warning of {} gives uncounted pixels, which only an uncounted \
                         pattern has",
                        self.standard()
                    )));
                }
                None
            }
        };
        Ok(report::Warning {
            kind,
            clause: rule.clause.to_owned(),
            start: self.clock.time(warning.start.timestamp)?,
            end: self.clock.time(warning.end.timestamp)?,
            area: self.whole_frame_area(
                &warning.limit,
                warning.area_pixels,
                warning.region_pixels,
            )?,
            interpretations: Vec::new(),
            uncounted,
            solid_angle: None,
            found_in: None,
            measured_with: None,
        })
    }
}

/// The interpretations the core names for a failure describe what the failure was measured to
/// hold: whether the video would pass without them is not known, see
/// `docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md`.
fn interpretations(failure: &Failure) -> Vec<String> {
    failure
        .interpretations()
        .map(|interpretation| interpretation.id.to_owned())
        .collect()
}

fn red_transition(transition: RedTransition) -> Result<report::RedTransition, MappingError> {
    let luminance = |units| {
        number(
            "red transition luminance",
            f64::from(units) / f64::from(LUMINANCE_UNITS_PER_CD_M2),
        )
    };
    Ok(match transition {
        RedTransition::Measured { red, other } => report::RedTransition::Measured {
            red_cd_m2: luminance(red)?,
            other_cd_m2: luminance(other)?,
        },
        RedTransition::NoCommonPair => report::RedTransition::NoCommonPair,
        RedTransition::GradualOnly => report::RedTransition::GradualOnly,
        RedTransition::RangeStart => report::RedTransition::RangeStart,
    })
}

fn flash_kind(kind: FlashKind) -> report::FailureKind {
    match kind {
        FlashKind::Luminance => report::FailureKind::LuminanceFlash,
        FlashKind::Red => report::FailureKind::RedFlash,
    }
}

fn frame_pixels(format: &FrameFormat) -> Result<NonZeroU32, MappingError> {
    u32::try_from(u64::from(format.width) * u64::from(format.height))
        .ok()
        .and_then(NonZeroU32::new)
        .ok_or_else(|| error("the frame has too many pixels for the report"))
}

/// An area limit's share of its region.
fn share(limit: &AreaLimit) -> Result<report::Number, MappingError> {
    number(
        "area limit",
        ratio(u64::from(limit.numerator), u64::from(limit.denominator)),
    )
}

/// The area limit, a share of the field `window` holds, as a share of the window's pixels. The
/// window holds every pixel the field reaches into, so it can have more pixels than the field,
/// see `docs/adr/0444-a-flash-window-holds-every-pixel-its-field-reaches-into.md`.
fn field_share(limit: &AreaLimit, window: Window) -> Result<report::Number, MappingError> {
    number(
        "area limit",
        ratio(
            u64::from(limit.numerator) * window.field_pixels(),
            u64::from(limit.denominator) * window.pixels(),
        ),
    )
}

fn seconds(interval: Interval) -> f64 {
    ratio(
        u64::from(interval.numerator()),
        u64::from(interval.denominator()),
    )
}

fn stripe_period(period: StripePeriod) -> Result<report::StripePeriod, MappingError> {
    let cycles =
        |millicycles: u32| number("stripe frequency", ratio(u64::from(millicycles), 1_000));
    Ok(report::StripePeriod {
        pixels: number(
            "stripe period",
            ratio(u64::from(period.sixteenths_of_a_pixel), 16),
        )?,
        cycles_per_degree: cycles(period.millicycles_per_degree)?,
        cycles_per_degree_at_coarse_end: period
            .millicycles_per_degree_at_coarse_end
            .map(cycles)
            .transpose()?,
    })
}

/// The photometric model with the light its curve reaches, from the core's constants.
fn photometric_model(model: PhotometricModel) -> report::PhotometricModel {
    let (curve, peak_cd_m2) = match model {
        PhotometricModel::Srgb => (report::Curve::Srgb, SDR_WHITE_CD_M2),
        PhotometricModel::Bt1886 => (report::Curve::Bt1886, SDR_WHITE_CD_M2),
        PhotometricModel::OfcomTable => (report::Curve::OfcomTable, SDR_WHITE_CD_M2),
        PhotometricModel::Gamma22 => (report::Curve::Gamma22, SDR_WHITE_CD_M2),
        PhotometricModel::Gamma28 => (report::Curve::Gamma28, SDR_WHITE_CD_M2),
        PhotometricModel::PngGamma(_) => (report::Curve::PngGamma, SDR_WHITE_CD_M2),
        PhotometricModel::Pq => (report::Curve::Pq, PQ_PEAK_CD_M2),
        PhotometricModel::Hlg => (report::Curve::Hlg, HLG_PEAK_CD_M2),
    };
    let stated_gamma = match model {
        PhotometricModel::PngGamma(gamma) => Some(gamma.scaled()),
        _ => None,
    };
    report::PhotometricModel {
        curve,
        peak_cd_m2,
        stated_gamma,
    }
}

fn comparison(comparison: Comparison) -> report::Comparison {
    match comparison {
        Comparison::MoreThan => report::Comparison::MoreThan,
        Comparison::OrMore => report::Comparison::AtLeast,
    }
}

fn number(quantity: &str, value: f64) -> Result<report::Number, MappingError> {
    report::Number::new(value)
        .ok_or_else(|| error(format!("the {quantity} is not a finite number")))
}

/// `micrometres` in millimetres.
fn millimetres(quantity: &str, micrometres: u64) -> Result<report::Number, MappingError> {
    #[expect(
        clippy::cast_precision_loss,
        reason = "a stated length is at most 10^9 micrometres, exact in a float, and the one division rounds once"
    )]
    number(quantity, micrometres as f64 / 1_000.0)
}

fn window_size(window: Window) -> Result<report::WindowSize, MappingError> {
    match (
        NonZeroU32::new(window.width),
        NonZeroU32::new(window.height),
        NonZeroU64::new(window.field_pixels()),
    ) {
        (Some(width), Some(height), Some(field_pixels)) => Ok(report::WindowSize {
            width,
            height,
            field_pixels,
        }),
        _ => Err(error("a window has no pixels")),
    }
}

/// The part of a window inside the frame. Its bounds end one past the last column and row.
fn placed_window(bounds: Bounds) -> Result<report::Window, MappingError> {
    let width = bounds
        .right
        .checked_sub(bounds.left)
        .and_then(NonZeroU32::new);
    let height = bounds
        .bottom
        .checked_sub(bounds.top)
        .and_then(NonZeroU32::new);
    match (width, height) {
        (Some(width), Some(height)) => Ok(report::Window {
            x: bounds.left,
            y: bounds.top,
            width,
            height,
        }),
        _ => Err(error("a window has no pixels inside the frame")),
    }
}

/// What the decoder and the analysis say about the video stream, for the report.
#[derive(Debug, Clone, Copy)]
pub struct Stream<'a> {
    /// FFmpeg's name for the codec.
    pub codec: &'a str,
    /// FFmpeg's name for the container format.
    pub container: &'a str,
    /// The index of the decoded video stream in the file.
    pub index: usize,
    /// How many frames the analysis measured.
    pub frames: u64,
    /// The timecode the file states for its first frame.
    pub start_timecode: Option<&'a StartTimecode>,
}

/// What the report says about the decoded video, whose frames end `end` after the first one
/// starts, or `None` when decoding stopped after a time range.
///
/// # Errors
///
/// [`MappingError`] when a slot of the frame rate that holds no frame starts before the first
/// frame, or a rate has a denominator of 0, which the decoder never gives.
pub fn video(
    format: &FrameFormat,
    end: Option<Seconds>,
    notes: &Notes,
    clock: Clock,
    stream: Stream<'_>,
) -> Result<report::Video, MappingError> {
    Ok(report::Video {
        width: format.width,
        height: format.height,
        frames: stream.frames,
        duration: clock
            .pass
            .map(length)
            .or_else(|| end.map(|end| clock.at(end))),
        loop_duration: clock.pass.and(end).map(length),
        frame_rate: notes
            .frame_rate_held
            .map(|rate| frame_rate(rate.numerator, rate.denominator))
            .transpose()?,
        scan: scan(format.field_order, notes),
        codec: stream.codec.to_owned(),
        container: stream.container.to_owned(),
        stream: u64::try_from(stream.index).map_err(|_| error("a stream index past 64 bits"))?,
        timecode: stream
            .start_timecode
            .map(|start| start_timecode(start, clock)),
        colour: colour(format.colour),
        dropped_pictures: notes
            .dropped_pictures
            .as_ref()
            .map(|dropped| dropped_pictures(dropped, clock))
            .transpose()?,
        empty_frame_slots: notes
            .empty_frame_slots
            .as_ref()
            .map(|slots| empty_frame_slots(slots, clock))
            .transpose()?,
        unstated_length: notes
            .unstated_length
            .map(|unstated| report::UnstatedLength {
                missing_at_the_end: unstated.missing_at_the_end,
            }),
        start_left_out: (notes.start_left_out() || notes.start_possibly_left_out())
            .then(|| {
                notes
                    .start_left_out_length
                    .map(stated_length)
                    .transpose()
                    .map(|length| report::StartLeftOut {
                        certain: notes.start_left_out(),
                        length,
                    })
            })
            .transpose()?,
    })
}

/// A kind of flashing that is not checked yet, as an entry of the list of what a pass does not
/// cover.
pub fn not_checked(kind: NotChecked) -> report::NotCovered {
    let id = match kind {
        NotChecked::MovingFlashes => report::NotCoveredId::MovingFlashes,
        NotChecked::FlashesBetweenFields => report::NotCoveredId::FlashesBetweenFields,
        NotChecked::BottomFieldFirst | NotChecked::TopFieldFirst => {
            report::NotCoveredId::OtherFieldOrder
        }
    };
    report::NotCovered::new(id, kind.in_words())
}

/// A length of time that is no time of the report, which would count from the first frame.
fn stated_length(ticks: Timestamp) -> Result<report::Time, MappingError> {
    let numerator = u64::try_from(ticks.pts)
        .ok()
        .and_then(|pts| pts.checked_mul(u64::from(ticks.time_base.numerator())))
        .ok_or_else(|| error("a length is negative or too long to write exactly"))?;
    Ok(report::Time::new(numerator, denominator(ticks.time_base)))
}

/// The timecode `start` of the first frame, and how the clock counts on from it.
fn start_timecode(start: &StartTimecode, clock: Clock) -> report::StartTimecode {
    let counting = clock.grid.and_then(Grid::counting);
    report::StartTimecode {
        start: start.text.clone(),
        source: match start.source {
            TimecodeSource::Container => report::TimecodeSource::Container,
            TimecodeSource::Stream => report::TimecodeSource::Stream,
        },
        frames_per_second: counting.map(Counting::per_second),
        drop_frame: timecode::parse(&start.text).is_some_and(timecode::Label::drop_frame),
    }
}

/// `numerator / denominator` frames per second.
fn frame_rate(numerator: u32, denominator: u32) -> Result<report::FrameRate, MappingError> {
    Ok(report::FrameRate::new(
        u64::from(numerator),
        NonZeroU64::new(u64::from(denominator))
            .ok_or_else(|| error("a frame rate of 0 frames per second"))?,
    ))
}

/// The scan of frames whose first frame has `first` as its field order, where `notes` count the frames with
/// another one.
const fn scan(first: FieldOrder, notes: &Notes) -> report::Scan {
    match first {
        _ if notes.frames_with_other_field_order > 0 => report::Scan::Mixed,
        FieldOrder::Progressive => report::Scan::Progressive,
        _ if notes.field_order_unstated => report::Scan::Interlaced,
        FieldOrder::TopFieldFirst => report::Scan::TopFieldFirst,
        FieldOrder::BottomFieldFirst => report::Scan::BottomFieldFirst,
    }
}

/// The pictures FFmpeg dropped inside the video, at times from the first frame.
fn dropped_pictures(
    dropped: &DroppedPictures,
    clock: Clock,
) -> Result<report::DroppedPictures, MappingError> {
    Ok(report::DroppedPictures {
        count: dropped.count,
        places: dropped.places,
        first: clock.time(dropped.first)?,
        last: clock.time(dropped.last)?,
    })
}

/// The slots of the frame rate that hold no frame, at times from the first frame.
fn empty_frame_slots(
    slots: &EmptyFrameSlots,
    clock: Clock,
) -> Result<report::EmptyFrameSlots, MappingError> {
    let rate = slots.frame_rate;
    Ok(report::EmptyFrameSlots {
        count: slots.count,
        frame_rate: frame_rate(rate.numerator, rate.denominator)?,
        first: clock.time(slots.first)?,
        last: clock.time(slots.last)?,
    })
}

/// The colour description by the names FFmpeg gives the tags. A PNG gamma, which FFmpeg has no
/// name for, is `png-gamma-` and the gamma, such as `png-gamma-0.55556`.
fn colour(colour: ColourDescription) -> report::ColourDescription {
    report::ColourDescription {
        primaries: match colour.primaries {
            Primaries::Bt709 => "bt709",
            Primaries::Bt601Line525 => "smpte170m",
            Primaries::Bt601Line625 => "bt470bg",
            Primaries::Bt2020 => "bt2020",
            Primaries::P3D65 => "smpte432",
            Primaries::P3Cinema => "smpte431",
        }
        .to_owned(),
        transfer: match colour.transfer {
            Transfer::Srgb => "iec61966-2-1".to_owned(),
            Transfer::SdrVideo => "bt709".to_owned(),
            Transfer::Gamma22 => "bt470m".to_owned(),
            Transfer::Gamma28 => "bt470bg".to_owned(),
            Transfer::PngGamma(gamma) => format!("png-gamma-{gamma}"),
            Transfer::Pq => "smpte2084".to_owned(),
            Transfer::Hlg => "arib-std-b67".to_owned(),
        },
        matrix: match colour.matrix {
            Matrix::Identity => "rgb",
            Matrix::Fcc => "fcc",
            Matrix::Ycgco => "ycgco",
            Matrix::Bt601 => "bt601",
            Matrix::Bt709 => "bt709",
            Matrix::Bt2020NonConstant => "bt2020nc",
            Matrix::Bt2020Constant => "bt2020c",
        }
        .to_owned(),
        range: match colour.range {
            Range::Narrow => report::CodeValueRange::Limited,
            Range::Full => report::CodeValueRange::Full,
        },
    }
}

/// The viewing condition the analysis used on frames of `format`'s size.
pub fn viewing_condition(
    condition: ViewingCondition,
    format: &FrameFormat,
) -> Result<report::ViewingCondition, MappingError> {
    match condition {
        ViewingCondition::Default => Ok(report::ViewingCondition::Default {
            display_width_css_px: DEFAULT_DISPLAY_WIDTH,
            display_height_css_px: DEFAULT_DISPLAY_HEIGHT,
            pattern_nearest_viewing_distance_picture_heights: number(
                "nearest viewing distance",
                f64::from(DEFAULT_PATTERN_VIEWING_DISTANCE_TENTHS_OF_PICTURE_HEIGHTS) / 10.0,
            )?,
            pattern_farthest_viewing_distance_picture_heights: number(
                "farthest viewing distance",
                f64::from(DEFAULT_FARTHEST_PATTERN_VIEWING_DISTANCE_PICTURE_HEIGHTS),
            )?,
        }),
        ViewingCondition::ShownAt(shown) => Ok(report::ViewingCondition::ShownAt {
            shown_width_css_px: shown.width(),
            shown_height_css_px: shown.height(),
            pattern_nearest_viewing_distance_css_px: DEFAULT_PATTERN_VIEWING_DISTANCE_CSS_PIXELS,
            pattern_farthest_viewing_distance_css_px:
                DEFAULT_FARTHEST_PATTERN_VIEWING_DISTANCE_CSS_PIXELS,
        }),
        ViewingCondition::Stated(stated) => {
            let (width, height) = stated.picture(format.width, format.height);
            let (screen, diagonal) = match stated.screen() {
                Screen::Diagonal(diagonal) => (
                    quantity::given(diagonal),
                    Some(millimetres("screen diagonal", diagonal.micrometres())?),
                ),
                // The command reads one unit for both sides; a caller of the core can give two.
                Screen::Picture { width, height } if width.unit() == height.unit() => (
                    format!("{}x{}", quantity::number(width), quantity::given(height)),
                    None,
                ),
                Screen::Picture { width, height } => (
                    format!("{}x{}", quantity::given(width), quantity::given(height)),
                    None,
                ),
            };
            Ok(report::ViewingCondition::Stated {
                screen,
                screen_diagonal_mm: diagonal,
                screen_width_mm: millimetres("screen width", width)?,
                screen_height_mm: millimetres("screen height", height)?,
                distance: quantity::given_distance(stated.distance()),
                viewing_distance_mm: millimetres(
                    "viewing distance",
                    stated.distance().nearest().micrometres(),
                )?,
                farthest_viewing_distance_mm: stated
                    .distance()
                    .farthest_of_a_range()
                    .map(|farthest| {
                        millimetres("farthest viewing distance", farthest.micrometres())
                    })
                    .transpose()?,
            })
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use seizurecheck_core::analysis::{Analysis, Analyzer};
    use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
    use seizurecheck_core::frame::{
        BitDepth, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
    };
    use std::num::NonZeroU64;

    use seizurecheck_core::rule_set::{ITU_R_BT1702_3, NHK_JBA_2020, RULE_SETS, RuleSet};
    use seizurecheck_core::viewing_condition::ViewingCondition;
    use seizurecheck_report as report;

    use seizurecheck_core::time_range::Seconds;

    use super::{Clock, Grid, count_limits, entries, offered_rule_sets, stretch_until};

    /// A failing result for tests of how the report joins the frame and field checks.
    pub(crate) fn flash_entries() -> (FrameFormat, Clock, Vec<super::Entry>) {
        let analysis = analysis_of_red_flashes(&[seizurecheck_core::rule_set::WCAG_2_3_1]);
        let results = entries(&analysis, clock(), &[], None).expect("a report of the flashes");
        (analysis.format, clock(), results)
    }

    #[test]
    fn a_non_finite_number_names_the_measurement() {
        let problem = super::number("stripe period", f64::NAN).expect_err("no number to write");
        assert_eq!(
            problem.to_string(),
            "the result of the analysis can't be put in a report: the stripe period is not a finite number"
        );
    }

    /// The fields of the core's result and of the rule data the mapping reads, by the type that
    /// holds them, with what the mapping does with each. A field the core adds to one of these
    /// types fails `every_field_of_the_core_s_result_is_mapped_or_left_out` until it is added
    /// here and, where a report needs it, mapped above.
    const FIELDS: &[(&str, &str, &str)] = &[
        ("Analysis", "format", "the video's size and colour"),
        ("Analysis", "frames", "the number of frames of the video"),
        ("Analysis", "viewing_condition", "the viewing condition"),
        ("Analysis", "results", "one entry per rule set"),
        ("CountStretch", "kind", "the counted kind"),
        ("CountStretch", "start", "the stretch start"),
        ("CountStretch", "end", "where the stretch stops"),
        ("CountStretch", "count", "the measured count"),
        ("CountStretch", "lower_bound", "count saturation"),
        (
            "RuleSetResult",
            "rule_set",
            "the entry's name, limits, interpretations and notes",
        ),
        ("RuleSetResult", "verdict", "the verdict"),
        (
            "RuleSetResult",
            "verdict_under_lenient_readings",
            "the verdict under the lenient readings",
        ),
        (
            "RuleSetResult",
            "failures",
            "the failures and the count stretches",
        ),
        (
            "RuleSetResult",
            "moving_flashes_elsewhere",
            "whether the verdict can name a stricter side",
        ),
        (
            "RuleSetResult",
            "transition_counts",
            "the measured count timeline",
        ),
        (
            "RuleSetResult",
            "largest_flash_areas",
            "the largest flash areas within the area limit",
        ),
        ("RuleSetResult", "warnings", "the warnings"),
        (
            "RuleSetResult",
            "pattern",
            "the pattern failures after the flash failures, and the pattern warnings",
        ),
        (
            "RuleSetResult",
            "photometric_model",
            "the photometric model",
        ),
        (
            "RuleSetResult",
            "numbers",
            "picks the strength limit a failure of a relaxed tier names",
        ),
        ("RuleSetResult", "interpretations", "the interpretations"),
        (
            "RuleSetResult",
            "window",
            "the window and the share of a windowed area",
        ),
        (
            "RuleSetResult",
            "other_windows",
            "the share of an area measured in another field",
        ),
        (
            "RuleSetResult",
            "flash_map",
            "the grid of counted transitions",
        ),
        ("Failure", "kind", "the failure's kind, with its limit"),
        ("Failure", "clause", "the clause"),
        (
            "Failure",
            "limit",
            "the limit, the kind of a scene change and the measurements",
        ),
        ("Failure", "start", "the start time and the still frame"),
        ("Failure", "end", "the end time"),
        ("Failure", "transitions", "the measured count"),
        (
            "Failure",
            "transitions_lower_bound",
            "whether the measured count is a lower bound",
        ),
        ("Failure", "area_pixels", "the area's pixels"),
        (
            "Failure",
            "region_pixels",
            "checked against the region of the area",
        ),
        ("Failure", "bounds", "the outline of the still frame"),
        (
            "Failure",
            "at_start",
            "checked against the second count of the marked picture",
        ),
        (
            "Failure",
            "window",
            "the window's place and the outline of the still frame",
        ),
        (
            "Failure",
            "focus",
            "the display focus and the first-frame still outline",
        ),
        (
            "Failure",
            "balanced_transitions",
            "the balanced transitions, and the interpretation a failure names from the share ADR 0158 gives",
        ),
        (
            "Failure",
            "red_transition",
            "the endpoint luminances or the reason they are unavailable",
        ),
        (
            "Failure",
            "lenient",
            "the interpretations the failure rests on and whether the lenient readings remove it",
        ),
        (
            "Failure",
            "synchronized_red",
            "a common area excludes ambiguity about asynchronous flashes",
        ),
        (
            "LenientOutcome",
            "rests_on",
            "the interpretations the failure rests on alone",
        ),
        (
            "LenientOutcome",
            "removed_together",
            "whether the lenient readings together remove the failure",
        ),
        (
            "BalancedTransitions",
            "transitions",
            "the transitions of the balanced transitions",
        ),
        (
            "BalancedTransitions",
            "balanced",
            "the balanced ones of them",
        ),
        ("Warning", "kind", "the warning's kind"),
        ("Warning", "clause", "the clause"),
        ("Warning", "start", "the start time"),
        ("Warning", "end", "the end time"),
        ("Warning", "area_pixels", "the area's pixels"),
        (
            "Warning",
            "region_pixels",
            "checked against the whole frame",
        ),
        (
            "Warning",
            "bounds",
            "left out: a warning gets no still frame, and the timeline shows where it is",
        ),
        ("PatternResult", "failures", "the pattern failures"),
        ("PatternResult", "warnings", "the pattern warnings"),
        (
            "PatternFailure",
            "kind",
            "the failure's kind and its limits",
        ),
        ("PatternFailure", "clause", "the clause"),
        (
            "PatternFailure",
            "recommendation",
            "whether the clause is a recommendation",
        ),
        (
            "PatternFailure",
            "start",
            "the start time and the still frame",
        ),
        ("PatternFailure", "end", "the end time"),
        ("PatternFailure", "onset", "the pattern's onset"),
        ("PatternFailure", "area_pixels", "the pattern area's pixels"),
        (
            "PatternFailure",
            "region_pixels",
            "checked against the whole frame",
        ),
        (
            "PatternFailure",
            "limit",
            "the area limit, checked against the rule's",
        ),
        ("PatternFailure", "bounds", "the outline of the still frame"),
        ("PatternFailure", "pairs", "the stripe pairs"),
        ("PatternFailure", "shortest_period", "the shortest period"),
        ("PatternFailure", "longest_period", "the longest period"),
        ("PatternFailure", "even_pixels", "the even pixels"),
        (
            "PatternFailure",
            "lenient",
            "the interpretations the failure rests on and whether the lenient readings remove it",
        ),
        ("PatternWarning", "kind", "the warning's kind"),
        ("PatternWarning", "start", "the start time"),
        ("PatternWarning", "end", "the end time"),
        ("PatternWarning", "area_pixels", "the area's pixels"),
        (
            "PatternWarning",
            "region_pixels",
            "checked against the whole frame",
        ),
        ("PatternWarning", "limit", "the area's limit"),
        (
            "PatternWarning",
            "bounds",
            "left out: a warning gets no still frame, and the timeline shows where it is",
        ),
        (
            "PatternWarning",
            "incoherent_pixels",
            "the uncounted pixels of an uncounted pattern",
        ),
        (
            "PatternWarning",
            "two_directional_pixels",
            "the uncounted pixels of an uncounted pattern",
        ),
        (
            "StripePeriod",
            "sixteenths_of_a_pixel",
            "the period in pixels",
        ),
        (
            "StripePeriod",
            "millicycles_per_degree",
            "the period in cycles per degree",
        ),
        (
            "StripePeriod",
            "millicycles_per_degree_at_coarse_end",
            "the period in cycles per degree where the coarse end of the band is taken",
        ),
        ("FrameTime", "frame", "which frame the still frame shows"),
        ("FrameTime", "timestamp", "the time"),
        ("Timestamp", "pts", "the time"),
        ("Timestamp", "time_base", "the time"),
        ("Bounds", "left", "a window's place or an outline"),
        ("Bounds", "top", "a window's place or an outline"),
        ("Bounds", "right", "a window's place or an outline"),
        ("Bounds", "bottom", "a window's place or an outline"),
        ("Window", "width", "the window's size"),
        ("Window", "height", "the window's size"),
        (
            "Window",
            "field_pixels",
            "the window's field and the area limit as a share of the window",
        ),
        ("RuleSet", "id", "the identifier and the kind"),
        ("RuleSet", "standard", "the name"),
        ("RuleSet", "short_name", "the short name"),
        ("RuleSet", "edition", "the edition"),
        ("RuleSet", "analysis_version", "the analysis version"),
        (
            "RuleSet",
            "sdr_video_display",
            "left out: the interpretations name the display",
        ),
        (
            "RuleSet",
            "hdr_numbers_above_cd_m2",
            "left out: the interpretations name the numbers a verdict used",
        ),
        (
            "RuleSet",
            "luminance_flash",
            "the count and area limits of both kinds",
        ),
        ("RuleSet", "red_flash", "the evidence note"),
        (
            "RuleSet",
            "relaxed_tier",
            "the limits of the tier and the count above which it applies",
        ),
        (
            "RuleSet",
            "scene_change",
            "the limits on scene changes and their count limit",
        ),
        (
            "RuleSet",
            "pattern",
            "whether the text has a pattern rule, and its limits",
        ),
        (
            "RuleSet",
            "extended_flashing",
            "whether the text names extended flashing, which its warnings come from",
        ),
        (
            "RuleSet",
            "interpretations",
            "left out: the result lists the ones relied on",
        ),
        (
            "FlashRule",
            "clause",
            "left out: each failure names its clause",
        ),
        (
            "FlashRule",
            "critical_difference",
            "left out: no measurement compares with it",
        ),
        (
            "FlashRule",
            "hdr_critical_difference",
            "left out: no measurement compares with it, and an interpretation names its source",
        ),
        (
            "FlashRule",
            "lookback",
            "left out: an interpretation names it",
        ),
        (
            "FlashRule",
            "luminance_transition",
            "left out: an interpretation names the transition model",
        ),
        (
            "FlashRule",
            "flash_limit",
            "the count limit, as transitions",
        ),
        (
            "FlashRule",
            "merge_interval",
            "left out: an interpretation names it",
        ),
        (
            "FlashRule",
            "admission",
            "whether the area limit applies to each transition",
        ),
        (
            "FlashRule",
            "bound_concurrent_area",
            "left out: the WCAG per-pixel area interpretation describes this bound",
        ),
        ("FlashRule", "area", "the area limit"),
        (
            "RelaxedTier",
            "clause",
            "left out: each failure and warning names its clause",
        ),
        (
            "RelaxedTier",
            "flash_limit",
            "the tier's count limit, as transitions",
        ),
        (
            "RelaxedTier",
            "strength",
            "the strength limit on SDR content",
        ),
        (
            "RelaxedTier",
            "hdr_strength",
            "the strength limit on PQ and HLG content",
        ),
        ("RelaxedTier", "longest", "the duration limit"),
        (
            "StrengthLimit",
            "change_cd_m2",
            "the strength limit of the tier",
        ),
        (
            "StrengthLimit",
            "comparison",
            "the strength limit's comparison",
        ),
        (
            "StrengthLimit",
            "bright_state_share",
            "the share of the darker state",
        ),
        (
            "ShareOfTheDarkerState",
            "darker_state_from_cd_m2",
            "the share of the darker state",
        ),
        (
            "ShareOfTheDarkerState",
            "numerator",
            "the share of the darker state",
        ),
        (
            "ShareOfTheDarkerState",
            "denominator",
            "the share of the darker state",
        ),
        ("Interval", "numerator", "the duration limit"),
        ("Interval", "denominator", "the duration limit"),
        (
            "SceneChangeRule",
            "clause",
            "left out: each failure names its clause",
        ),
        (
            "SceneChangeRule",
            "strength",
            "left out: the area of a scene change counts the pixels that broke it",
        ),
        (
            "SceneChangeRule",
            "hdr_strength",
            "left out: the area of a scene change counts the pixels that broke it",
        ),
        (
            "SceneChangeRule",
            "area",
            "the area limit of a scene change",
        ),
        (
            "SceneChangeRule",
            "luminance_transition",
            "left out: an interpretation names the transition model",
        ),
        (
            "SceneChangeRule",
            "slow_inversions",
            "left out: an interpretation says that inversions count however long they take",
        ),
        ("SceneChangeRule", "run_limit", "the count limit"),
        (
            "PatternRule",
            "clause",
            "the clause of the pattern warnings",
        ),
        (
            "PatternRule",
            "recommendation",
            "left out: each failure says whether its clause is a recommendation",
        ),
        (
            "PatternRule",
            "stationary_pairs",
            "the stripe pairs that count",
        ),
        (
            "PatternRule",
            "changing_pairs",
            "the stripe pairs that count",
        ),
        (
            "PatternRule",
            "stationary_area",
            "checked against a failure's limit",
        ),
        (
            "PatternRule",
            "changing_area",
            "checked against a failure's limit",
        ),
        (
            "PatternRule",
            "time_on_screen",
            "left out: the onset and an interpretation name it",
        ),
        (
            "PatternRule",
            "text_states_time",
            "left out: a short pattern warning says the text gives no time",
        ),
        (
            "PatternRule",
            "flowing_exempt",
            "left out: a flowing pattern warning says the text exempts it",
        ),
        (
            "PatternRule",
            "checkerboards_exempt",
            "left out: an interpretation names it",
        ),
        (
            "PatternRule",
            "limits_in_the_rule",
            "left out: it decides whether leaving the rule out is a lenient reading",
        ),
        (
            "PatternRule",
            "interpretations",
            "left out: the result lists the ones relied on",
        ),
        (
            "RedFlashRule",
            "single_channel_extrema",
            "left out: the WCAG interpretation identifies the red readings",
        ),
        (
            "RedFlashRule",
            "red_share_extrema",
            "left out: the WCAG interpretation identifies the red readings",
        ),
        (
            "RedFlashRule",
            "clause",
            "left out: each failure names its clause",
        ),
        (
            "RedFlashRule",
            "chromaticity_distance",
            "left out: an interpretation names it",
        ),
        ("RedFlashRule", "distance_evidence", "the evidence note"),
        (
            "AreaLimit",
            "region",
            "checked against the failure's region",
        ),
        ("AreaLimit", "numerator", "the area limit"),
        ("AreaLimit", "denominator", "the area limit"),
        ("AreaLimit", "comparison", "the area limit's comparison"),
        ("EvidenceNote", "id", "the evidence note"),
        ("EvidenceNote", "summary", "the evidence note"),
        ("EvidenceNote", "record", "the evidence note"),
        ("Interpretation", "id", "the interpretation"),
        ("Interpretation", "summary", "the interpretation's title"),
        (
            "Interpretation",
            "applied_reading",
            "the interpretation's applied reading, through RuleSet::applied_reading_of",
        ),
        ("Interpretation", "record", "the interpretation's record"),
        (
            "Interpretation",
            "relied_on",
            "left out: the core lists only the ones relied on",
        ),
        (
            "Interpretation",
            "lenient",
            "the class of its lenient reading, through RuleSet::lenient_of",
        ),
        (
            "Interpretation",
            "applies_to",
            "which failures list it as evaluated or not evaluated",
        ),
        ("FrameFormat", "width", "the video's width"),
        ("FrameFormat", "height", "the video's height"),
        ("FrameFormat", "bit_depth", "the still frames"),
        ("FrameFormat", "colour", "the colour description"),
        (
            "FrameFormat",
            "field_order",
            "left out: the decoder's interpretations name a mix",
        ),
        ("ColourDescription", "primaries", "the colour description"),
        ("ColourDescription", "transfer", "the colour description"),
        ("ColourDescription", "matrix", "the colour description"),
        (
            "ColourDescription",
            "range",
            "the colour description and the still frames",
        ),
    ];

    /// The core's sources that define the types of `FIELDS` and the enums of `MATCHED`.
    const CORE_SOURCES: &[&str] = &[
        include_str!("../../seizurecheck-core/src/analysis/result.rs"),
        include_str!("../../seizurecheck-core/src/pattern.rs"),
        include_str!("../../seizurecheck-core/src/rule_set.rs"),
        include_str!("../../seizurecheck-core/src/rule_set/interpretation.rs"),
        include_str!("../../seizurecheck-core/src/flash/counting.rs"),
        include_str!("../../seizurecheck-core/src/flash/balance.rs"),
        include_str!("../../seizurecheck-core/src/frame.rs"),
        include_str!("../../seizurecheck-core/src/colour.rs"),
        include_str!("../../seizurecheck-core/src/viewing_condition.rs"),
        include_str!("../../seizurecheck-core/src/photometry.rs"),
    ];

    /// An analysis under every rule set the command offers of a frame that switches between
    /// saturated red and black, which fails each of them with luminance flashes and red flashes,
    /// and WCAG inside a window.
    fn failing_analysis() -> Analysis {
        analysis_of_red_flashes(&offered_rule_sets())
    }

    #[test]
    fn one_report_keeps_sampled_and_synchronized_red_pacing_distinct() {
        use seizurecheck_core::rule_set::{OFCOM_ANNEX_1, WCAG_2_3_1};
        let mut rule = WCAG_2_3_1;
        rule.interpretations = OFCOM_ANNEX_1.interpretations;
        // A dark red against black has no red share to follow, so only the sampled reading
        // counts the first burst.
        let analysis = analysis_of(&[rule], 67, |frame, _| {
            if frame < 16 {
                if frame / 2 % 2 == 1 {
                    [0, 0, 0]
                } else {
                    [120, 0, 0]
                }
            } else if frame >= 50 && (frame - 50) / 2 % 2 == 1 {
                [255, 0, 220]
            } else {
                [255, 0, 0]
            }
        });
        let results = entries(&analysis, clock(), &[], None).unwrap();
        let [sampled, synchronized] = results[0].result.failures.as_slice() else {
            panic!("expected the two separated bursts");
        };
        assert!(
            sampled
                .lenient_readings_evaluated
                .iter()
                .any(|id| id == "nine-frames-are-360-ms")
        );
        assert!(
            synchronized
                .lenient_readings_not_evaluated
                .iter()
                .any(|id| id == "leading-edge-spacing-on-synchronized-red")
        );
        assert!(
            !synchronized
                .lenient_readings_evaluated
                .iter()
                .any(|id| id == "nine-frames-are-360-ms")
        );
        let input = report::InputFile {
            name: "pacing.mkv".to_owned(),
            size_bytes: 0,
            sha3_256: report::Sha3Digest([0; 32]),
        };
        report::Report::new(
            "test",
            input,
            super::video(
                &analysis.format,
                None,
                &seizurecheck_decode::Notes::default(),
                clock(),
                super::Stream {
                    codec: "h264",
                    container: "matroska,webm",
                    index: 0,
                    frames: analysis.frames,
                    start_timecode: None,
                },
            )
            .unwrap(),
            super::viewing_condition(analysis.viewing_condition, &analysis.format).unwrap(),
            Vec::new(),
            results.into_iter().map(|entry| entry.result).collect(),
        )
        .unwrap();
    }

    #[test]
    fn a_picture_with_a_unit_per_side_writes_both() {
        use seizurecheck_core::viewing_condition::{Length, LengthUnit, Screen};
        let format = FrameFormat {
            width: 64,
            height: 36,
            bit_depth: BitDepth::new(8).expect("8 bits"),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::Srgb,
                matrix: Matrix::Identity,
                range: Range::Full,
            },
            field_order: FieldOrder::Progressive,
        };
        let screen = |width, height| {
            let condition = ViewingCondition::stated(
                Screen::Picture { width, height },
                Length::new(700_000, LengthUnit::Centimetre),
            )
            .expect("a screen and a distance");
            match super::viewing_condition(condition, &format).expect("a viewing condition") {
                report::ViewingCondition::Stated { screen, .. } => screen,
                report::ViewingCondition::Default { .. }
                | report::ViewingCondition::ShownAt { .. } => panic!("a stated condition"),
            }
        };
        assert_eq!(
            screen(
                Length::new(1_000_000, LengthUnit::Metre),
                Length::new(500_000, LengthUnit::Centimetre)
            ),
            "1mx50cm"
        );
        assert_eq!(
            screen(
                Length::new(1_000_000, LengthUnit::Metre),
                Length::new(500_000, LengthUnit::Metre)
            ),
            "1x0.5m"
        );
    }

    #[test]
    fn count_queries_use_the_area_and_viewing_window_instead_of_a_pixel_maximum() {
        use seizurecheck_core::analysis::CountKind;
        use seizurecheck_core::rule_set::WCAG_2_3_1;
        let narrow = analysis_of(&[ITU_R_BT1702_3, WCAG_2_3_1], 10, |frame, pixel| {
            if pixel % 64 < 10 && frame % 2 == 1 {
                [255; 3]
            } else {
                [0; 3]
            }
        });
        assert_eq!(narrow.results[0].transition_counts, []);
        let counts = &narrow.results[1].transition_counts;
        assert_eq!(
            counts
                .iter()
                .filter(|stretch| stretch.kind == CountKind::Luminance)
                .map(|stretch| stretch.count)
                .collect::<Vec<_>>(),
            [1, 2, 3, 4, 5, 6, 7, 8, 9]
        );

        let mixed = analysis_of(&[ITU_R_BT1702_3], 10, |frame, pixel| {
            if frame == 1 || (pixel % 64 < 10 && frame % 2 == 1) {
                [255; 3]
            } else {
                [0; 3]
            }
        });
        assert_eq!(
            mixed.results[0]
                .transition_counts
                .iter()
                .map(|stretch| stretch.count)
                .collect::<Vec<_>>(),
            [1, 2]
        );
    }

    #[test]
    fn scattered_saturated_pixels_do_not_saturate_the_window_count() {
        use seizurecheck_core::rule_set::WCAG_2_3_1;
        // The scattered pixels exceed a window's area threshold in total,
        // but no window holds enough of them. Only the first two changes
        // cover enough area; a per-pixel or whole-frame shortcut is wrong.
        let analysis = analysis_of(&[ITU_R_BT1702_3, WCAG_2_3_1], 20, |frame, pixel| {
            let scattered = pixel % 64 % 4 == 0 && pixel / 64 % 4 == 0;
            if frame == 1 || (frame % 2 == 1 && scattered) {
                [255; 3]
            } else {
                [0; 3]
            }
        });
        for result in &analysis.results {
            assert_eq!(
                result
                    .transition_counts
                    .iter()
                    .map(|stretch| stretch.count)
                    .collect::<Vec<_>>(),
                [1, 2]
            );
            assert!(
                result
                    .transition_counts
                    .iter()
                    .all(|stretch| !stretch.lower_bound)
            );
        }
    }

    #[test]
    fn a_ten_transition_burst_is_counted_exactly_by_every_rule_set() {
        use seizurecheck_core::analysis::CountKind;
        let analysis = analysis_of(&RULE_SETS, 40, |frame, _| {
            if frame < 10 && frame % 2 == 1 {
                [255, 0, 0]
            } else {
                [0; 3]
            }
        });
        for result in &analysis.results {
            for kind in [CountKind::Luminance, CountKind::Red] {
                let counts: Vec<_> = result
                    .transition_counts
                    .iter()
                    .filter(|stretch| stretch.kind == kind)
                    .collect();
                assert_eq!(
                    counts
                        .iter()
                        .map(|stretch| stretch.count)
                        .collect::<Vec<_>>(),
                    [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1],
                    "{:?}, {kind:?}",
                    result.rule_set.id
                );
                assert!(counts.iter().all(|stretch| !stretch.lower_bound));
            }
        }
    }

    #[test]
    fn a_count_stretch_goes_until_the_frame_the_next_one_starts_at() {
        // Frame 1 is stored at 33 ms, before its slot at 33.3 ms.
        let clock = thirty_frames_a_second();
        let at = Timestamp {
            pts: 33,
            time_base: TimeBase::new(1, 1000).expect("a time base"),
        };
        let end = stretch_until(clock, at, None).expect("a time");
        assert_eq!(end, clock.time(at).expect("a time"));
        assert_eq!(end.frame(), Some(1));
        // A range that ends before it cuts the stretch at the frame shown at its end.
        let cut = stretch_until(
            clock,
            at,
            Some(Seconds::new(1, NonZeroU64::new(50).unwrap())),
        )
        .expect("a time");
        assert_eq!(cut.frame(), Some(0));
    }

    #[test]
    fn public_counts_keep_red_and_scene_changes_separate_and_stop_at_the_last_frame() {
        use seizurecheck_core::analysis::CountKind;
        let red = analysis_of_red_flashes(&[NHK_JBA_2020]);
        let counts = &red.results[0].transition_counts;
        let red_counts: Vec<_> = counts
            .iter()
            .filter(|stretch| stretch.kind == CountKind::Red)
            .collect();
        assert_eq!(
            red_counts
                .iter()
                .map(|stretch| stretch.count)
                .collect::<Vec<_>>(),
            (1..=19).collect::<Vec<_>>()
        );
        assert!(!red_counts.last().unwrap().lower_bound);
        assert_eq!(red_counts.last().unwrap().end, timestamp(19));

        let white = analysis_of(&[NHK_JBA_2020], 20, |frame, _| {
            if frame % 2 == 0 { [0; 3] } else { [255; 3] }
        });
        let counts = &white.results[0].transition_counts;
        for (kind, highest, lower_bound) in [
            (CountKind::Luminance, 19, false),
            (CountKind::SceneChange, 4, true),
        ] {
            let counts: Vec<_> = counts
                .iter()
                .filter(|stretch| stretch.kind == kind)
                .collect();
            assert_eq!(
                counts
                    .iter()
                    .map(|stretch| stretch.count)
                    .collect::<Vec<_>>(),
                (1..=highest).collect::<Vec<_>>()
            );
            assert_eq!(counts.last().unwrap().lower_bound, lower_bound);
            assert_eq!(counts.last().unwrap().end, timestamp(19));
        }
    }

    fn analysis_of_red_flashes(rule_sets: &[RuleSet]) -> Analysis {
        analysis_of(rule_sets, 20, |frame, _| {
            if frame % 2 == 0 {
                [0, 0, 0]
            } else {
                [255, 0, 0]
            }
        })
    }

    /// An analysis of lights in two groups that are lit in turn: squares of 2 pixels, of which
    /// those of even columns and rows are white while those of odd columns and rows are black,
    /// and both change every two frames.
    fn analysis_of_lights_lit_in_turn(rule_sets: &[RuleSet]) -> Analysis {
        analysis_of(rule_sets, 30, |frame, pixel| {
            let lit = usize::from(frame % 4 >= 2);
            let (column, row) = (pixel % 64, pixel / 64);
            if (column / 2) % 2 == lit && (row / 2) % 2 == lit {
                [255, 255, 255]
            } else {
                [0, 0, 0]
            }
        })
    }

    /// An analysis of `frames` frames of 64 by 36 pixels at 20 frames per second. `colour` gives
    /// the colour of a pixel, counted in row order, at a frame.
    fn analysis_of(
        rule_sets: &[RuleSet],
        frames: i64,
        colour: impl Fn(i64, usize) -> [u16; 3],
    ) -> Analysis {
        let format = FrameFormat {
            width: 64,
            height: 36,
            bit_depth: BitDepth::new(8).expect("8 bits"),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::Srgb,
                matrix: Matrix::Identity,
                range: Range::Full,
            },
            field_order: FieldOrder::Progressive,
        };
        let mut analyzer = Analyzer::new(rule_sets, ViewingCondition::Default, format)
            .expect("the format can be analysed");
        for frame in 0..frames {
            let samples = (0..64 * 36)
                .flat_map(|pixel| colour(frame, pixel))
                .collect();
            let frame = Frame::new(format, timestamp(frame), Pixels::PackedRgb(samples))
                .expect("a valid frame");
            analyzer.push(&frame).expect("the frame is analysed");
        }
        analyzer.finish().expect("a result")
    }

    fn timestamp(pts: i64) -> Timestamp {
        Timestamp {
            pts,
            time_base: TimeBase::new(1, 20).expect("a time base"),
        }
    }

    /// The clock of frames at 30 a second, stored in milliseconds.
    pub(crate) fn thirty_frames_a_second() -> Clock {
        Clock {
            first: Timestamp {
                pts: 0,
                time_base: TimeBase::new(1, 1000).expect("a time base"),
            },
            grid: Some(Grid {
                numerator: 30,
                denominator: NonZeroU64::MIN,
                timecode: None,
            }),
            pass: None,
        }
    }

    pub(crate) fn clock() -> Clock {
        Clock {
            first: timestamp(0),
            grid: None,
            pass: None,
        }
    }

    /// The text of `pub struct name` or `pub enum name` in the core's sources, from the line
    /// after its opening brace to its closing one.
    fn definition(kind: &str, name: &str) -> Vec<&'static str> {
        let opening = format!("pub {kind} {name} {{");
        let source = CORE_SOURCES
            .iter()
            .find_map(|source| source.find(&opening).map(|start| &source[start..]))
            .unwrap_or_else(|| panic!("the core has no {kind} {name}"));
        source
            .lines()
            .skip(1)
            .take_while(|line| *line != "}")
            .collect()
    }

    /// The fields of `pub struct name`: the lines one level in that name a field.
    fn fields(name: &str) -> Vec<String> {
        definition("struct", name)
            .into_iter()
            .filter_map(|line| line.strip_prefix("    "))
            .filter(|line| !line.starts_with([' ', '/', '#']))
            .filter_map(field_name)
            .collect()
    }

    /// The name of the field a line one level into a struct declares, or `None`.
    fn field_name(line: &str) -> Option<String> {
        let declaration = line
            .strip_prefix("pub(crate) ")
            .or_else(|| line.strip_prefix("pub "))
            .unwrap_or(line);
        declaration
            .split_once(':')
            .map(|(field, _)| field.to_owned())
    }

    /// The variants of `pub enum name`: the lines one level in that start with a capital letter.
    fn variants(name: &str) -> Vec<String> {
        definition("enum", name)
            .into_iter()
            .filter_map(|line| line.strip_prefix("    "))
            .filter(|line| line.starts_with(|first: char| first.is_ascii_uppercase()))
            .map(|line| {
                line.chars()
                    .take_while(|character| character.is_alphanumeric())
                    .collect()
            })
            .collect()
    }

    #[test]
    fn the_failing_analysis_fails_every_rule_set_with_both_kinds() {
        let analysis = failing_analysis();
        assert_eq!(analysis.results.len(), offered_rule_sets().len());
        for result in &analysis.results {
            let kinds: Vec<_> = result.failures.iter().map(|failure| failure.kind).collect();
            assert!(
                kinds.contains(&seizurecheck_core::rule_set::FlashKind::Luminance)
                    && kinds.contains(&seizurecheck_core::rule_set::FlashKind::Red),
                "{}",
                result.rule_set.standard
            );
        }
        assert!(analysis.results.iter().any(|result| {
            result
                .failures
                .iter()
                .any(|failure| failure.window.is_some())
        }));
    }

    #[test]
    fn the_command_offers_every_rule_set() {
        let ids = |rule_sets: &[RuleSet]| -> Vec<&'static str> {
            rule_sets
                .iter()
                .map(|rule_set| rule_set.id.as_str())
                .collect()
        };
        assert_eq!(ids(&offered_rule_sets()), ids(&RULE_SETS));
    }

    #[test]
    fn every_failure_under_the_nhk_jba_guideline_names_its_limit() {
        let analysis = analysis_of_red_flashes(&[NHK_JBA_2020]);
        let entries = entries(&analysis, clock(), &[], None).expect("a report");
        let limits: Vec<(report::FailureKind, &report::Limit)> = entries[0]
            .result
            .failures
            .iter()
            .map(|failure| (failure.kind, &failure.limit))
            .collect();

        assert!(limits.contains(&(
            report::FailureKind::LuminanceFlash,
            &report::Limit::RelaxedFlashes
        )));
        assert!(limits.contains(&(report::FailureKind::RedFlash, &report::Limit::FlashLimit)));
        assert!(limits.contains(&(
            report::FailureKind::SceneChange,
            &report::Limit::SceneChanges
        )));
        assert_eq!(
            entries[0].stills.len(),
            entries[0].result.failures.len(),
            "one still frame per failure"
        );
    }

    #[test]
    fn a_failure_with_its_transitions_balanced_names_the_interpretation() {
        // A box is 4 pixels a side on this frame and holds one square of each group, so every
        // transition is balanced. Half of the frame, 1,152 pixels, changes every two frames. At
        // 20 frames per second the seventh change is at frame 14, and 8 changes lie from there
        // to frame 29.
        let analysis = analysis_of_lights_lit_in_turn(&[ITU_R_BT1702_3]);
        let entries = entries(&analysis, clock(), &[], None).expect("a report");
        let result = &entries[0].result;
        let [failure] = &result.failures[..] else {
            panic!("one failure expected, found {:?}", result.failures);
        };

        assert_eq!(
            failure.balanced_transitions,
            report::BalancedTransitions::new(NonZeroU64::new(9_216).expect("non-zero"), 9_216)
        );
        assert_eq!(failure.interpretations, ["motion-counts-as-flashing"]);
        assert!(!failure.rests_on_interpretation);
        assert!(
            result
                .interpretations
                .iter()
                .any(|interpretation| interpretation.id == "motion-counts-as-flashing"),
            "{:?}",
            result.interpretations
        );
    }

    #[test]
    fn a_flash_of_the_whole_frame_names_no_interpretation() {
        // The whole frame of 2,304 pixels changes at every frame. Its seventh transition is at
        // frame 7, and 13 frames lie from there to frame 19.
        let analysis = analysis_of_red_flashes(&[ITU_R_BT1702_3]);
        let entries = entries(&analysis, clock(), &[], None).expect("a report");
        let result = &entries[0].result;
        let luminance = result
            .failures
            .iter()
            .find(|failure| failure.kind == report::FailureKind::LuminanceFlash)
            .expect("a failure for luminance flashes");
        let red = result
            .failures
            .iter()
            .find(|failure| failure.kind == report::FailureKind::RedFlash)
            .expect("a failure for red flashes");

        assert_eq!(
            luminance.balanced_transitions,
            report::BalancedTransitions::new(NonZeroU64::new(29_952).expect("non-zero"), 0)
        );
        assert_eq!(red.balanced_transitions, None);
        assert_eq!(luminance.red_transition, None);
        assert!(matches!(red.red_transition,
            Some(report::RedTransition::Measured { red_cd_m2, other_cd_m2 })
                if red_cd_m2 != report::Number::from(0) && other_cd_m2 == report::Number::from(0)
        ));
        for failure in &result.failures {
            assert_eq!(failure.interpretations, Vec::<String>::new());
        }
        assert!(
            result
                .interpretations
                .iter()
                .all(|interpretation| interpretation.id != "motion-counts-as-flashing")
        );
    }

    #[test]
    fn the_nhk_jba_guideline_has_a_count_limit_per_kind_and_effect() {
        let limit = |kind, limit, effect| report::CountLimit {
            kind,
            limit,
            effect,
        };
        assert_eq!(
            count_limits(&NHK_JBA_2020),
            [
                limit(
                    report::FailureKind::LuminanceFlash,
                    6,
                    report::CountEffect::RelaxedTier
                ),
                limit(
                    report::FailureKind::LuminanceFlash,
                    10,
                    report::CountEffect::Fails
                ),
                limit(report::FailureKind::RedFlash, 6, report::CountEffect::Fails),
                limit(
                    report::FailureKind::SceneChange,
                    3,
                    report::CountEffect::Fails
                ),
            ]
        );
    }

    #[test]
    fn every_field_of_the_core_s_result_is_mapped_or_left_out() {
        let mut owners: Vec<&str> = FIELDS.iter().map(|&(owner, _, _)| owner).collect();
        owners.dedup();
        for owner in owners {
            let listed: Vec<&str> = FIELDS
                .iter()
                .filter(|&&(listed_owner, _, _)| listed_owner == owner)
                .map(|&(_, field, _)| field)
                .collect();
            assert_eq!(
                fields(owner),
                listed,
                "the core's {owner} has other fields than FIELDS lists. Map each new one in \
                 mapping.rs, or add it to FIELDS with the reason it is left out, in the core's \
                 order."
            );
        }
    }

    /// The enums of the core the mapping matches on, with the variants it maps. The mapping names
    /// each variant, so a new one stops the build; this list says so in a test too.
    const MATCHED: &[(&str, &[&str])] = &[
        (
            "Limit",
            &[
                "Flashes",
                "RelaxedFlashes",
                "RelaxedStrength",
                "RelaxedDuration",
                "SceneChanges",
                "MovingFlashes",
            ],
        ),
        (
            "RedTransition",
            &["Measured", "NoCommonPair", "GradualOnly", "RangeStart"],
        ),
        (
            "WarningKind",
            &[
                "RelaxedTier",
                "ExtendedFlashing",
                "MovingFlash",
                "LargeInView",
            ],
        ),
        ("PatternKind", &["Stationary", "Changing"]),
        (
            "PatternWarningKind",
            &[
                "PatternsAddUp",
                "UncountedPattern",
                "FlowingPattern",
                "ShortPattern",
            ],
        ),
        ("FlashKind", &["Luminance", "Red"]),
        ("CountKind", &["Luminance", "Red", "SceneChange"]),
        (
            "Lenient",
            &[
                "Evaluated",
                "AppliedIsLenient",
                "NeedsASecondStage",
                "NoLenientReading",
            ],
        ),
        ("AreaTest", &["FlashArea", "EachTransition"]),
        ("Region", &["WholeFrame", "Window"]),
        ("Comparison", &["MoreThan", "OrMore"]),
        ("ViewingCondition", &["Default", "Stated", "ShownAt"]),
        ("Screen", &["Diagonal", "Picture"]),
        (
            "PhotometricModel",
            &[
                "Srgb",
                "Bt1886",
                "OfcomTable",
                "Gamma22",
                "Gamma28",
                "PngGamma",
                "Pq",
                "Hlg",
            ],
        ),
    ];

    #[test]
    fn every_variant_of_the_core_s_enums_the_mapping_matches_is_mapped() {
        for &(name, mapped) in MATCHED {
            assert_eq!(
                variants(name),
                mapped,
                "the core's {name} has other variants than mapping.rs maps. Map each new one, \
                 then list it in MATCHED."
            );
        }
    }

    #[test]
    fn each_photometric_model_keeps_its_curve_and_the_light_it_reaches() {
        use seizurecheck_core::photometry::PhotometricModel;
        use seizurecheck_report::{Curve, PhotometricModel as Model};

        let mapped = super::photometric_model;
        let model = |curve, peak_cd_m2| Model {
            curve,
            peak_cd_m2,
            stated_gamma: None,
        };
        assert_eq!(mapped(PhotometricModel::Srgb), model(Curve::Srgb, 200));
        assert_eq!(mapped(PhotometricModel::Bt1886), model(Curve::Bt1886, 200));
        assert_eq!(
            mapped(PhotometricModel::OfcomTable),
            model(Curve::OfcomTable, 200)
        );
        assert_eq!(
            mapped(PhotometricModel::Gamma22),
            model(Curve::Gamma22, 200)
        );
        assert_eq!(
            mapped(PhotometricModel::Gamma28),
            model(Curve::Gamma28, 200)
        );
        let gamma = seizurecheck_core::colour::PngGamma::new(55_556).expect("a gamma");
        assert_eq!(
            mapped(PhotometricModel::PngGamma(gamma)),
            Model {
                stated_gamma: Some(55_556),
                ..model(Curve::PngGamma, 200)
            }
        );
        assert_eq!(mapped(PhotometricModel::Pq), model(Curve::Pq, 10_000));
        assert_eq!(mapped(PhotometricModel::Hlg), model(Curve::Hlg, 1_000));
    }
}
