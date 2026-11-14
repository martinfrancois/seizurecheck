//! From the analysis core's result to the report's input model.
//!
//! The rule sets, their names, limits, interpretations and evidence notes all come from the
//! core's data. A case the report has no place for, such as a kind of failure it has no name for
//! or a region that contradicts the rule set, is a [`MappingError`], and the run gives no verdict:
//! a report that left it out would claim more than the analysis found. The test at the end of
//! this file fails when the core's result gains a field, so that a new field is mapped or
//! deliberately left out, never lost. What the core does not say yet, and how the report records
//! that, is in
//! `docs/adr/0110-the-report-says-where-the-cores-result-is-incomplete.md`.

use std::fmt;
use std::num::{NonZeroU32, NonZeroU64};

use psecheck_core::analysis::{Analysis, Bounds, Failure, Limit, RuleSetResult, Verdict, Window};
use psecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use psecheck_core::frame::{FrameFormat, TimeBase, Timestamp};
use psecheck_core::photometry::{HLG_PEAK_CD_M2, PQ_PEAK_CD_M2, PhotometricModel, SDR_WHITE_CD_M2};
use psecheck_core::rule_set::{AreaTest, Comparison, FlashKind, RULE_SETS, Region, RuleSet};
use psecheck_core::time_range::Seconds;
use psecheck_core::viewing_condition::{
    DEFAULT_DISPLAY_HEIGHT, DEFAULT_DISPLAY_WIDTH,
    DEFAULT_PATTERN_VIEWING_DISTANCE_TENTHS_OF_PICTURE_HEIGHTS, ViewingCondition,
};
use psecheck_report as report;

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

fn error(what: impl Into<String>) -> MappingError {
    MappingError(what.into())
}

/// Turns timestamps into times from the start of the video.
#[derive(Debug, Clone, Copy)]
pub struct Clock {
    /// The timestamp of the first frame, which is time 0.
    pub first: Timestamp,
}

impl Clock {
    /// The time from the first frame to `timestamp`, exact.
    pub fn time(self, timestamp: Timestamp) -> Result<report::Time, MappingError> {
        self.seconds(timestamp)
            .map(|seconds| report::Time::new(seconds.numerator(), seconds.denominator()))
    }

    /// The time from the first frame to `timestamp`, exact, as the core counts time.
    pub fn seconds(self, timestamp: Timestamp) -> Result<Seconds, MappingError> {
        let time_base = self.first.time_base;
        if timestamp.time_base != time_base {
            return Err(error(
                "a timestamp has another time base than the first frame",
            ));
        }
        let ticks = timestamp
            .pts
            .checked_sub(self.first.pts)
            .and_then(|ticks| u64::try_from(ticks).ok())
            .ok_or_else(|| error("a timestamp lies before the first frame"))?;
        let numerator = ticks
            .checked_mul(u64::from(time_base.numerator()))
            .ok_or_else(|| error("a time is too large to write exactly"))?;
        Ok(Seconds::new(numerator, denominator(time_base)))
    }
}

fn denominator(time_base: TimeBase) -> NonZeroU64 {
    NonZeroU64::new(u64::from(time_base.denominator()))
        .expect("a time base has a denominator above 0")
}

/// Whether the report has a place for every result the rule set can give.
///
/// It has none yet for the limits of a relaxed tier, for the warning of a pass through one, or
/// for scene changes, so the NHK/JBA guideline is not offered. Why, and what must exist before it
/// is:
/// `docs/adr/0088-the-command-offers-a-rule-set-once-the-report-can-show-its-results.md`.
fn can_be_reported(rule_set: &RuleSet) -> bool {
    rule_set.relaxed_tier.is_none() && rule_set.scene_change.is_none()
}

/// The rule sets the command offers, in psecheck's order: the core's rule sets whose results
/// the report can show.
pub fn offered_rule_sets() -> Vec<RuleSet> {
    RULE_SETS.into_iter().filter(can_be_reported).collect()
}

/// One rule set's entry with what the summary needs besides it.
#[derive(Debug, Clone)]
pub struct Entry {
    /// The entry of the report.
    pub result: report::RuleSetResult,
    /// The edition of the rule set's text, for the summary.
    pub edition: &'static str,
}

/// The entries of the analysed rule sets, in the order of the analysis, each listing the
/// interpretations of the decoder after its own.
pub fn entries(
    analysis: &Analysis,
    clock: Clock,
    decoder: &[report::Interpretation],
) -> Result<Vec<Entry>, MappingError> {
    analysis
        .results
        .iter()
        .map(|result| {
            Ok(Entry {
                result: entry(result, &analysis.format, clock, decoder)?,
                edition: result.rule_set.edition,
            })
        })
        .collect()
}

fn entry(
    result: &RuleSetResult,
    format: &FrameFormat,
    clock: Clock,
    decoder: &[report::Interpretation],
) -> Result<report::RuleSetResult, MappingError> {
    let rule_set = &result.rule_set;
    if !can_be_reported(rule_set) || !result.warnings.is_empty() {
        return Err(error(format!(
            "the report can't show the results of the rule set {} yet: it has no place for a \
             relaxed tier, its warnings or scene changes",
            rule_set.standard
        )));
    }
    let id = rule_set.id.as_str().to_owned();
    // The report has the kinds of the pattern check, and this mapping does not fill them yet.
    // Leaving a pattern failure out would contradict the verdict, and leaving a warning out
    // would hide it, so the run gives no verdict instead.
    if result
        .pattern
        .as_ref()
        .is_some_and(|pattern| !pattern.failures.is_empty() || !pattern.warnings.is_empty())
    {
        return Err(error(format!(
            "the command does not put the pattern check's findings under {} into reports yet",
            rule_set.standard
        )));
    }
    let failures = result
        .failures
        .iter()
        .map(|failure| self::failure(rule_set, result.window, failure, format, clock))
        .collect::<Result<Vec<_>, _>>()?;
    // The core keeps the count only during a failure, where it is one more than the limit, so
    // the stretches are the failures. The entry says so with its scope.
    let transition_counts = result
        .failures
        .iter()
        .zip(&failures)
        .map(|(found, mapped)| report::CountStretch {
            kind: mapped.kind,
            start: mapped.start,
            end: mapped.end,
            count: found.transitions,
        })
        .collect();
    let limit = rule_set.luminance_flash.transition_limit();
    let interpretations = result
        .interpretations
        .iter()
        .map(|interpretation| report::Interpretation {
            id: interpretation.id.to_owned(),
            title: interpretation.summary.to_owned(),
            record: interpretation.record.to_owned(),
        })
        .chain(decoder.iter().cloned())
        .collect();
    let evidence = rule_set.red_flash.distance_evidence;
    Ok(report::RuleSetResult {
        id,
        name: rule_set.standard.to_owned(),
        kind: if rule_set.id.is_proposal() {
            report::RuleSetKind::Proposal
        } else {
            report::RuleSetKind::Standard
        },
        analysis_version: rule_set.analysis_version,
        verdict: match result.verdict {
            Verdict::Pass => report::Verdict::Pass,
            Verdict::Fail => report::Verdict::Fail,
        },
        provisional: rule_set.provisional,
        failures,
        // A result with a warning was refused above.
        warnings: Vec::new(),
        interpretations,
        transition_counts,
        // Red flashes have the limits of luminance flashes, with a count of their own.
        count_limits: vec![
            report::CountLimit {
                kind: report::FailureKind::LuminanceFlash,
                limit,
            },
            report::CountLimit {
                kind: report::FailureKind::RedFlash,
                limit,
            },
        ],
        transition_counts_scope: report::CountScope::FailuresOnly,
        window: result.window.map(window_size).transpose()?,
        photometric_model: photometric_model(result.photometric_model)?,
        evidence_notes: vec![report::EvidenceNote {
            id: evidence.id.to_owned(),
            summary: evidence.summary.to_owned(),
            record: evidence.record.to_owned(),
        }],
        pattern_rule: rule_set.pattern.is_some(),
    })
}

fn failure(
    rule_set: &RuleSet,
    window: Option<Window>,
    failure: &Failure,
    format: &FrameFormat,
    clock: Clock,
) -> Result<report::Failure, MappingError> {
    let kind = match failure.kind {
        FlashKind::Luminance => report::FailureKind::LuminanceFlash,
        FlashKind::Red => report::FailureKind::RedFlash,
        other => return Err(error(format!("the report has no name for a {other}"))),
    };
    if failure.limit != Limit::Flashes {
        return Err(error(format!(
            "a failure of {} breaks a limit the report has no measurement for",
            rule_set.standard
        )));
    }
    // A red flash has the count and area limits of a luminance flash.
    let flash = &rule_set.luminance_flash;
    let limit = flash.transition_limit();
    if failure.transitions <= limit {
        return Err(error(format!(
            "a failure of {} counts {} transitions, within the limit of {limit}",
            rule_set.standard, failure.transitions
        )));
    }
    Ok(report::Failure {
        kind,
        clause: failure.clause.to_owned(),
        start: clock.time(failure.start.timestamp)?,
        end: clock.time(failure.end.timestamp)?,
        measurements: vec![report::Measurement {
            quantity: report::Quantity::TransitionsInOneSecond,
            measured: number(f64::from(failure.transitions))?,
            // The core stops counting at one more than the limit.
            lower_bound: true,
            limit: number(f64::from(limit))?,
            comparison: report::Comparison::MoreThan,
        }],
        area: area(rule_set, window, failure, format)?,
        // The core does not say yet which failure rests on an interpretation alone.
        interpretations: Vec::new(),
        rests_on_interpretation: false,
    })
}

fn area(
    rule_set: &RuleSet,
    window: Option<Window>,
    failure: &Failure,
    format: &FrameFormat,
) -> Result<report::Area, MappingError> {
    let flash = &rule_set.luminance_flash;
    let frame_pixels = u64::from(format.width) * u64::from(format.height);
    let frame = u32::try_from(frame_pixels)
        .ok()
        .and_then(NonZeroU32::new)
        .ok_or_else(|| error("the frame has too many pixels for the report"))?;
    if failure.area_pixels > frame_pixels {
        return Err(error(format!(
            "a failure of {} has a flash area larger than the frame",
            rule_set.standard
        )));
    }
    let pixels = u32::try_from(failure.area_pixels)
        .map_err(|_| error("a flash area has too many pixels for the report"))?;
    match flash.area_test() {
        // The area limit was spent on each transition, so the flash area is the frame's share
        // and any pixel over the count fails.
        AreaTest::EachTransition => Ok(report::Area::whole_frame(
            pixels,
            frame,
            number(0.0)?,
            report::Comparison::MoreThan,
        )),
        AreaTest::FlashArea => {
            let limit =
                number(f64::from(flash.area.numerator) / f64::from(flash.area.denominator))?;
            let comparison = comparison(flash.area.comparison)?;
            match (flash.area.region, window, failure.window) {
                (Region::WholeFrame, None, None) if failure.region_pixels == frame_pixels => {
                    Ok(report::Area::whole_frame(pixels, frame, limit, comparison))
                }
                (Region::Window { .. }, Some(whole), Some(placed))
                    if failure.region_pixels == whole.pixels() =>
                {
                    Ok(report::Area::part_of_window(
                        pixels,
                        placed_window(placed)?,
                        window_size(whole)?,
                        limit,
                        comparison,
                    ))
                }
                _ => Err(error(format!(
                    "a failure of {} gives a region that does not fit the rule set's area limit",
                    rule_set.standard
                ))),
            }
        }
        _ => Err(error(format!(
            "{} applies its area limit in a way the report does not know",
            rule_set.standard
        ))),
    }
}

/// The photometric model with the light its curve reaches, from the core's constants.
fn photometric_model(model: PhotometricModel) -> Result<report::PhotometricModel, MappingError> {
    let (curve, peak_cd_m2) = match model {
        PhotometricModel::Srgb => (report::Curve::Srgb, SDR_WHITE_CD_M2),
        PhotometricModel::Bt1886 => (report::Curve::Bt1886, SDR_WHITE_CD_M2),
        PhotometricModel::OfcomTable => (report::Curve::OfcomTable, SDR_WHITE_CD_M2),
        PhotometricModel::Pq => (report::Curve::Pq, PQ_PEAK_CD_M2),
        PhotometricModel::Hlg => (report::Curve::Hlg, HLG_PEAK_CD_M2),
        _ => return Err(error("a photometric model the report has no name for")),
    };
    Ok(report::PhotometricModel { curve, peak_cd_m2 })
}

fn comparison(comparison: Comparison) -> Result<report::Comparison, MappingError> {
    match comparison {
        Comparison::MoreThan => Ok(report::Comparison::MoreThan),
        Comparison::OrMore => Ok(report::Comparison::AtLeast),
        _ => Err(error("a comparison the report has no name for")),
    }
}

fn number(value: f64) -> Result<report::Number, MappingError> {
    report::Number::new(value).ok_or_else(|| error("a value is not a finite number"))
}

fn window_size(window: Window) -> Result<report::WindowSize, MappingError> {
    match (
        NonZeroU32::new(window.width),
        NonZeroU32::new(window.height),
    ) {
        (Some(width), Some(height)) => Ok(report::WindowSize { width, height }),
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

/// What the report says about the decoded video.
pub fn video(format: &FrameFormat, duration: Option<report::Time>) -> report::Video {
    report::Video {
        width: format.width,
        height: format.height,
        duration,
        colour: colour(format.colour),
    }
}

/// The colour description by the names FFmpeg gives the tags.
fn colour(colour: ColourDescription) -> report::ColourDescription {
    report::ColourDescription {
        primaries: match colour.primaries {
            Primaries::Bt709 => "bt709",
            Primaries::Bt601Line525 => "smpte170m",
            Primaries::Bt601Line625 => "bt470bg",
            Primaries::Bt2020 => "bt2020",
            Primaries::P3D65 => "smpte432",
        }
        .to_owned(),
        transfer: match colour.transfer {
            Transfer::Srgb => "iec61966-2-1",
            Transfer::SdrVideo => "bt709",
            Transfer::Pq => "smpte2084",
            Transfer::Hlg => "arib-std-b67",
        }
        .to_owned(),
        matrix: match colour.matrix {
            Matrix::Identity => "rgb",
            Matrix::Bt601 => "bt601",
            Matrix::Bt709 => "bt709",
            Matrix::Bt2020NonConstant => "bt2020nc",
        }
        .to_owned(),
        range: match colour.range {
            Range::Narrow => "limited",
            Range::Full => "full",
        }
        .to_owned(),
    }
}

/// The viewing condition the analysis used.
pub fn viewing_condition(
    condition: ViewingCondition,
) -> Result<report::ViewingCondition, MappingError> {
    match condition {
        ViewingCondition::Default => Ok(report::ViewingCondition::Default {
            display_width_css_px: DEFAULT_DISPLAY_WIDTH,
            display_height_css_px: DEFAULT_DISPLAY_HEIGHT,
            pattern_viewing_distance_picture_heights: number(
                f64::from(DEFAULT_PATTERN_VIEWING_DISTANCE_TENTHS_OF_PICTURE_HEIGHTS) / 10.0,
            )?,
        }),
        ViewingCondition::Stated(stated) => Ok(report::ViewingCondition::Stated {
            screen_width_mm: stated.screen_width_mm(),
            screen_height_mm: stated.screen_height_mm(),
            viewing_distance_mm: stated.viewing_distance_mm(),
        }),
        _ => Err(error("a viewing condition the report has no place for")),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use psecheck_core::analysis::{Analysis, Analyzer};
    use psecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
    use psecheck_core::frame::{
        BitDepth, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
    };
    use psecheck_core::rule_set::{NHK_JBA_2020, RULE_SETS, RuleSet};
    use psecheck_core::viewing_condition::ViewingCondition;

    use super::{Clock, entries, offered_rule_sets};

    /// The fields of the core's result, by the type that holds them, with what the mapping does
    /// with each. A field the core adds fails `every_field_of_the_core_s_result_is_mapped_or_left_out`
    /// until it is added here and, where a report needs it, mapped above.
    const FIELDS: &[(&str, &str, &str)] = &[
        ("Analysis", "format", "the video's size and colour"),
        (
            "Analysis",
            "frames",
            "left out: the summary counts the frames itself",
        ),
        ("Analysis", "viewing_condition", "the viewing condition"),
        ("Analysis", "results", "one entry per rule set"),
        (
            "RuleSetResult",
            "rule_set",
            "the entry's name, limits, interpretations and notes",
        ),
        ("RuleSetResult", "verdict", "the verdict"),
        (
            "RuleSetResult",
            "failures",
            "the failures and the count stretches",
        ),
        (
            "RuleSetResult",
            "photometric_model",
            "the photometric model",
        ),
        ("RuleSetResult", "interpretations", "the interpretations"),
        (
            "RuleSetResult",
            "warnings",
            "refused when there is one: the report can't show it yet",
        ),
        (
            "RuleSetResult",
            "pattern",
            "no verdict where it holds a finding: the mapping of pattern results comes later",
        ),
        (
            "RuleSetResult",
            "window",
            "the window and the share of a windowed area",
        ),
        ("Failure", "kind", "the failure's kind"),
        ("Failure", "clause", "the clause"),
        (
            "Failure",
            "limit",
            "refused unless it is the flash limit, which the measurement states",
        ),
        ("Failure", "start", "the start time"),
        ("Failure", "end", "the end time"),
        (
            "Failure",
            "transitions",
            "the measured count, a lower bound",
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
            "window",
            "the window's place and the outline of the still frame",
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
        ("RuleSet", "id", "the identifier and the kind"),
        ("RuleSet", "standard", "the name"),
        ("RuleSet", "edition", "the summary and the help"),
        ("RuleSet", "provisional", "the provisional mark"),
        ("RuleSet", "analysis_version", "the analysis version"),
        (
            "RuleSet",
            "sdr_video_display",
            "left out: the interpretations name the display",
        ),
        (
            "RuleSet",
            "luminance_flash",
            "the count and area limits of both kinds",
        ),
        ("RuleSet", "red_flash", "the evidence note"),
        ("RuleSet", "pattern", "whether the text has a pattern rule"),
        (
            "RuleSet",
            "relaxed_tier",
            "refused when there is one: the report can't show its limits yet",
        ),
        (
            "RuleSet",
            "scene_change",
            "refused when there is one: the report can't show its limit yet",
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
        ("FlashRule", "area", "the area limit"),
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
        ("Interpretation", "record", "the interpretation's record"),
        (
            "Interpretation",
            "relied_on",
            "left out: the core lists only the ones relied on",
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

    /// An analysis under every rule set the command offers of a frame that switches between
    /// saturated red and black, which fails each of them with luminance flashes and red flashes,
    /// and WCAG inside a window.
    fn failing_analysis() -> Analysis {
        analysis_of_red_flashes(&offered_rule_sets())
    }

    fn analysis_of_red_flashes(rule_sets: &[RuleSet]) -> Analysis {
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
        for frame in 0..20 {
            let colour: [u16; 3] = if frame % 2 == 0 {
                [0, 0, 0]
            } else {
                [255, 0, 0]
            };
            let timestamp = Timestamp {
                pts: frame,
                time_base: TimeBase::new(1, 20).expect("a time base"),
            };
            let pixels = Pixels::PackedRgb(colour.repeat(64 * 36));
            let frame = Frame::new(format, timestamp, pixels).expect("a valid frame");
            analyzer.push(&frame).expect("the frame is analysed");
        }
        analyzer.finish().expect("a result")
    }

    /// The `(type, field)` pairs a `{:#?}`-free `{:?}` output names.
    fn fields_in_debug(text: &str) -> BTreeSet<(String, String)> {
        let mut found = BTreeSet::new();
        let mut types: Vec<Option<String>> = Vec::new();
        let mut word = String::new();
        let mut last_word = String::new();
        let mut characters = text.chars().peekable();
        while let Some(character) = characters.next() {
            match character {
                '"' => {
                    while let Some(inside) = characters.next() {
                        match inside {
                            '\\' => {
                                characters.next();
                            }
                            '"' => break,
                            _ => {}
                        }
                    }
                }
                '{' => types.push(Some(std::mem::take(&mut last_word))),
                '(' | '[' => types.push(None),
                '}' | ')' | ']' => {
                    types.pop();
                }
                ':' => {
                    if let Some(Some(owner)) = types.last()
                        && !last_word.is_empty()
                    {
                        found.insert((owner.clone(), last_word.clone()));
                    }
                }
                _ if character.is_alphanumeric() || character == '_' => {
                    word.push(character);
                    if !characters
                        .peek()
                        .is_some_and(|next| next.is_alphanumeric() || *next == '_')
                    {
                        last_word = std::mem::take(&mut word);
                    }
                }
                _ => {}
            }
        }
        found
    }

    #[test]
    fn the_failing_analysis_fails_every_rule_set_with_both_kinds() {
        let analysis = failing_analysis();
        assert_eq!(analysis.results.len(), offered_rule_sets().len());
        for result in &analysis.results {
            assert_eq!(result.failures.len(), 2, "{}", result.rule_set.standard);
        }
        assert!(analysis.results.iter().any(|result| {
            result
                .failures
                .iter()
                .any(|failure| failure.window.is_some())
        }));
    }

    #[test]
    fn the_command_offers_every_rule_set_but_the_nhk_jba_guideline() {
        let offered: Vec<&str> = offered_rule_sets()
            .iter()
            .map(|rule_set| rule_set.id.as_str())
            .collect();
        let others: Vec<&str> = RULE_SETS
            .iter()
            .map(|rule_set| rule_set.id.as_str())
            .filter(|&id| id != "nhk-jba-2020")
            .collect();
        assert_eq!(offered, others);
    }

    /// When this test fails because the mapping gives a report, the report can show the
    /// results of the NHK/JBA guideline: offer the rule set, and remove the test and
    /// `can_be_reported`.
    #[test]
    fn a_result_under_the_nhk_jba_guideline_gets_no_report_yet() {
        let analysis = analysis_of_red_flashes(&[NHK_JBA_2020]);
        let clock = Clock {
            first: Timestamp {
                pts: 0,
                time_base: TimeBase::new(1, 20).expect("a time base"),
            },
        };
        let refused = entries(&analysis, clock, &[]).expect_err("no report");
        assert_eq!(
            refused.to_string(),
            "the result of the analysis can't be put in a report: the report can't show the \
             results of the rule set NHK/JBA guideline yet: it has no place for a relaxed tier, \
             its warnings or scene changes"
        );
    }

    #[test]
    fn every_field_of_the_core_s_result_is_mapped_or_left_out() {
        let types: BTreeSet<&str> = FIELDS.iter().map(|&(owner, _, _)| owner).collect();
        let found: BTreeSet<(String, String)> =
            fields_in_debug(&format!("{:?}", failing_analysis()))
                .into_iter()
                .filter(|(owner, _)| types.contains(owner.as_str()))
                .collect();
        let listed: BTreeSet<(String, String)> = FIELDS
            .iter()
            .map(|&(owner, field, _)| (owner.to_owned(), field.to_owned()))
            .collect();

        let unlisted: Vec<_> = found.difference(&listed).collect();
        let gone: Vec<_> = listed.difference(&found).collect();
        assert!(
            unlisted.is_empty(),
            "the core's result has fields the mapping neither uses nor leaves out on purpose: \
             {unlisted:?}. Map each in mapping.rs, or add it to FIELDS with the reason it is \
             left out."
        );
        assert!(
            gone.is_empty(),
            "FIELDS names fields the core no longer has: {gone:?}"
        );
    }

    /// The enums of the core the mapping matches on, with the variants it maps. The core marks
    /// them `#[non_exhaustive]`, so each match needs an arm for variants added later, which
    /// gives no verdict. This list is checked against the core's source, so a new variant fails
    /// this test before it can reach a run.
    const MATCHED: &[(&str, &str, &[&str])] = &[
        ("rule_set.rs", "FlashKind", &["Luminance", "Red"]),
        ("rule_set.rs", "AreaTest", &["FlashArea", "EachTransition"]),
        ("rule_set.rs", "Region", &["WholeFrame", "Window"]),
        ("rule_set.rs", "Comparison", &["MoreThan", "OrMore"]),
        (
            "viewing_condition.rs",
            "ViewingCondition",
            &["Default", "Stated"],
        ),
        (
            "photometry.rs",
            "PhotometricModel",
            &["Srgb", "Bt1886", "OfcomTable", "Pq", "Hlg"],
        ),
    ];

    fn core_source(file: &str) -> &'static str {
        match file {
            "rule_set.rs" => include_str!("../../psecheck-core/src/rule_set.rs"),
            "viewing_condition.rs" => include_str!("../../psecheck-core/src/viewing_condition.rs"),
            "photometry.rs" => include_str!("../../psecheck-core/src/photometry.rs"),
            other => panic!("no source of the core named {other}"),
        }
    }

    /// The variants of `pub enum name` in `source`: the lines one level in that start with a
    /// capital letter.
    fn variants(source: &str, name: &str) -> Vec<String> {
        let start = source
            .find(&format!("pub enum {name} {{"))
            .unwrap_or_else(|| panic!("the core has no enum {name}"));
        source[start..]
            .lines()
            .skip(1)
            .take_while(|line| *line != "}")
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
    fn every_variant_of_the_core_s_enums_the_mapping_matches_is_mapped() {
        for &(file, name, mapped) in MATCHED {
            assert_eq!(
                variants(core_source(file), name),
                mapped,
                "the core's {name} has other variants than mapping.rs maps. Map each new one, \
                 then list it in MATCHED."
            );
        }
    }

    #[test]
    fn each_photometric_model_keeps_its_curve_and_the_light_it_reaches() {
        use psecheck_core::photometry::PhotometricModel;
        use psecheck_report::{Curve, PhotometricModel as Model};

        let mapped = |model| super::photometric_model(model).expect("a known model");
        let model = |curve, peak_cd_m2| Model { curve, peak_cd_m2 };
        assert_eq!(mapped(PhotometricModel::Srgb), model(Curve::Srgb, 200));
        assert_eq!(mapped(PhotometricModel::Bt1886), model(Curve::Bt1886, 200));
        assert_eq!(
            mapped(PhotometricModel::OfcomTable),
            model(Curve::OfcomTable, 200)
        );
        assert_eq!(mapped(PhotometricModel::Pq), model(Curve::Pq, 10_000));
        assert_eq!(mapped(PhotometricModel::Hlg), model(Curve::Hlg, 1_000));
    }
}
