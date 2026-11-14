//! What the HTML template shows, as ready strings and drawing coordinates. Every value that
//! comes from the caller stays a plain string here; the template escapes it.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::num::NonZeroU64;

use askama::Template;

use super::Still;
use super::format;
use super::palette::{DARK, LIGHT, OUTLINE_INNER, OUTLINE_OUTER, Theme};
use crate::model::{
    Area, Comparison, CountLimit, CountScope, CountStretch, Curve, Failure, FailureKind,
    Measurement, PhotometricModel, Quantity, Region, Report, RuleSetKind, RuleSetResult,
    SCHEMA_VERSION, Time, TimeRange, Verdict, ViewingCondition, Warning, WarningKind,
};

/// Where decision records are read, so the report can link each interpretation to its record.
const RECORD_BASE: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/");

/// Width of the drawing area of the timeline and the chart, in SVG units.
const DRAWING_WIDTH: f64 = 1000.0;

/// Height of the chart's drawing area and its margin at the top, in SVG units.
const CHART_HEIGHT: f64 = 200.0;
const CHART_TOP: f64 = 10.0;

/// The narrowest bar on the timeline, so that a failure of one instant stays visible.
const MIN_BAR_WIDTH: f64 = 3.0;

/// A still frame with its PNG ready to embed.
pub(crate) struct EncodedStill<'report> {
    pub(crate) still: &'report Still,
    pub(crate) data_uri: String,
}

#[derive(Template)]
#[template(path = "report.html")]
pub(crate) struct Page {
    title: String,
    counts: String,
    time_range: Option<String>,
    not_checked: Option<String>,
    summary: Vec<SummaryRow>,
    viewing: Viewing,
    rule_sets: Vec<RuleSetView>,
    about: Vec<Fact>,
    light: Theme,
    dark: Theme,
    outline_outer: &'static str,
    outline_inner: &'static str,
    drawing_width: String,
    chart_height: String,
    start_label: String,
}

struct SummaryRow {
    anchor: String,
    name: String,
    verdict: VerdictView,
    notes: Vec<&'static str>,
    reason: String,
}

struct VerdictView {
    word: &'static str,
    class: &'static str,
}

struct Viewing {
    warning: bool,
    text: String,
}

struct RuleSetView {
    anchor: String,
    name: String,
    verdict: VerdictView,
    notes: Vec<&'static str>,
    analysis_version: u32,
    failures: Vec<FailureView>,
    warnings: Vec<String>,
    interpretations: Vec<InterpretationView>,
    evidence_notes: Vec<InterpretationView>,
    window: Option<String>,
    photometric_model: String,
    timeline: Timeline,
    chart: Chart,
}

struct FailureView {
    heading: String,
    clause: String,
    measurements: Vec<String>,
    area: String,
    rests_on: Option<String>,
    stills: Vec<StillView>,
}

struct StillView {
    data_uri: String,
    width: u32,
    height: u32,
    outline: Option<Rectangle>,
    caption: String,
}

struct Rectangle {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

struct InterpretationView {
    url: String,
    title: String,
    id: String,
}

struct Timeline {
    failures: Vec<Bar>,
    warnings: Vec<Bar>,
    end_label: String,
    entries: Vec<String>,
}

struct Bar {
    x: String,
    width: String,
}

struct Chart {
    title: &'static str,
    label: String,
    series: Vec<Series>,
    limits: Vec<LimitLine>,
    y_max: u32,
    end_label: String,
    summary: String,
    scope_note: Option<&'static str>,
}

struct Series {
    class: &'static str,
    label: String,
    points: String,
}

struct LimitLine {
    class: &'static str,
    y: String,
    label: String,
}

/// One dash pattern per limit line, so a chart with two limits tells them apart. A rule set has
/// at most one limit per kind, and there are three kinds; a fourth line would reuse the first
/// pattern rather than go missing.
const LIMIT_CLASSES: [&str; 3] = ["limit-first", "limit-second", "limit-third"];

struct Fact {
    label: &'static str,
    value: String,
}

impl Page {
    pub(crate) fn new(report: &Report, stills: &[EncodedStill<'_>]) -> Self {
        let drawn = Drawn::of(report);
        Self {
            title: format!("psecheck report: {}", report.input.name),
            counts: counts(&report.rule_sets),
            time_range: report.time_range.map(time_range_note),
            not_checked: not_checked(&report.not_checked),
            summary: report.rule_sets.iter().map(summary_row).collect(),
            viewing: viewing(&report.viewing_condition),
            rule_sets: report
                .rule_sets
                .iter()
                .map(|rule_set| rule_set_view(rule_set, drawn, stills))
                .collect(),
            about: about(report),
            light: LIGHT,
            dark: DARK,
            outline_outer: OUTLINE_OUTER,
            outline_inner: OUTLINE_INNER,
            drawing_width: coordinate(DRAWING_WIDTH),
            chart_height: coordinate(CHART_HEIGHT),
            start_label: format::time(drawn.start),
        }
    }
}

/// The stretch of time the timeline and the chart draw: the whole video, or the time range the
/// verdicts cover.
#[derive(Clone, Copy)]
struct Drawn {
    start: Time,
    end: Time,
}

impl Drawn {
    fn of(report: &Report) -> Self {
        let zero = Time::new(0, NonZeroU64::MIN);
        match report.time_range {
            Some(range) => Self {
                start: range.from,
                end: range.to,
            },
            None => Self {
                start: zero,
                end: report.video.duration.unwrap_or(zero),
            },
        }
    }
}

fn counts(rule_sets: &[RuleSetResult]) -> String {
    let fails = rule_sets
        .iter()
        .filter(|rule_set| rule_set.verdict == Verdict::Fail)
        .count();
    let passes = rule_sets.len() - fails;
    let checked = if rule_sets.len() == 1 {
        "rule set checked"
    } else {
        "rule sets checked"
    };
    let fail_word = if fails == 1 { "fails" } else { "fail" };
    let pass_word = if passes == 1 { "passes" } else { "pass" };
    format!(
        "{} {checked}: {fails} {fail_word}, {passes} {pass_word}.",
        rule_sets.len()
    )
}

/// What psecheck does not check yet, as one sentence, or nothing when it checks everything.
fn not_checked(items: &[String]) -> Option<String> {
    let (last, rest) = items.split_last()?;
    let named = if rest.is_empty() {
        last.clone()
    } else {
        format!("{} and {last}", rest.join(", "))
    };
    Some(format!(
        "psecheck does not check {named} yet, so a pass says nothing about them."
    ))
}

/// The photometric model as a reader needs it: which curve and how bright.
pub(crate) fn photometric_model(model: PhotometricModel) -> String {
    let peak = format::grouped(u64::from(model.peak_cd_m2));
    match model.curve {
        Curve::Srgb => format!("the sRGB curve, white at {peak} cd/m2"),
        Curve::Bt1886 => format!("a BT.1886 display, white at {peak} cd/m2"),
        Curve::OfcomTable => format!("Ofcom's voltage table, white at {peak} cd/m2"),
        Curve::Pq => format!("the PQ curve at the luminance it codes, up to {peak} cd/m2"),
        Curve::Hlg => format!("an HLG reference display with its peak at {peak} cd/m2"),
    }
}

fn anchor(rule_set: &RuleSetResult) -> String {
    format!("rule-set-{}", rule_set.id)
}

fn verdict(verdict: Verdict) -> VerdictView {
    match verdict {
        Verdict::Pass => VerdictView {
            word: "Passes",
            class: "pass",
        },
        Verdict::Fail => VerdictView {
            word: "Fails",
            class: "fail",
        },
    }
}

fn notes(rule_set: &RuleSetResult) -> Vec<&'static str> {
    let mut notes = Vec::new();
    if rule_set.kind == RuleSetKind::Proposal {
        notes.push("A proposal, not a standard.");
    }
    if rule_set.provisional {
        notes.push(
            "Provisional verdict: built from drafts and secondary sources, not from the \
             published text.",
        );
    }
    if !rule_set.pattern_rule {
        notes.push("The text has no pattern rule, so this verdict says nothing about patterns.");
    }
    notes
}

fn summary_row(rule_set: &RuleSetResult) -> SummaryRow {
    let reason = match rule_set.failures.split_first() {
        Some((first, rest)) => {
            let more = match rest.len() {
                0 => String::new(),
                1 => " 1 more failure below.".to_owned(),
                count => format!(" {count} more failures below."),
            };
            format!(
                "{}: {}, over {}, from {} to {}.{more}",
                kind_label(first.kind),
                first
                    .measurements
                    .iter()
                    .map(measurement)
                    .collect::<Vec<_>>()
                    .join(", "),
                area(&first.area),
                format::time(first.start),
                format::time(first.end),
            )
        }
        None => match rule_set.warnings.len() {
            0 => "No failures.".to_owned(),
            1 => "No failures, 1 warning.".to_owned(),
            count => format!("No failures, {count} warnings."),
        },
    };
    SummaryRow {
        anchor: anchor(rule_set),
        name: rule_set.name.clone(),
        verdict: verdict(rule_set.verdict),
        notes: notes(rule_set),
        reason,
    }
}

pub(crate) fn kind_label(kind: FailureKind) -> &'static str {
    match kind {
        FailureKind::LuminanceFlash => "Luminance flashes",
        FailureKind::RedFlash => "Red flashes",
        FailureKind::SceneChange => "Scene changes",
        FailureKind::StationaryPattern => "Stationary pattern",
        FailureKind::ChangingPattern => "Changing pattern",
    }
}

/// What a count of this kind counts, in a sentence such as "8 transitions in one second".
fn counted(kind: FailureKind) -> &'static str {
    match kind {
        FailureKind::LuminanceFlash | FailureKind::RedFlash => "transitions",
        FailureKind::SceneChange => "scene changes",
        // A pattern is judged by its area and time on screen, and no rule set counts patterns
        // per second, so a count of patterns would be a mapping mistake.
        FailureKind::StationaryPattern | FailureKind::ChangingPattern => "patterns",
    }
}

/// What a failure's area is the area of.
fn area_label(kind: FailureKind) -> &'static str {
    match kind {
        FailureKind::LuminanceFlash | FailureKind::RedFlash | FailureKind::SceneChange => {
            "Flash area"
        }
        FailureKind::StationaryPattern | FailureKind::ChangingPattern => "Pattern area",
    }
}

pub(crate) fn measurement(measurement: &Measurement) -> String {
    let (measured, limit) = format::against(
        measurement.measured.value(),
        measurement.limit.value(),
        format::NUMBER_PLACES,
    );
    let measured = if measurement.lower_bound {
        format!("at least {measured}")
    } else {
        measured
    };
    match measurement.quantity {
        Quantity::TransitionsInOneSecond => format!(
            "{measured} transitions in one second ({})",
            format::limit(measurement.comparison, &limit)
        ),
        Quantity::SceneChangesInOneSecond => format!(
            "{measured} scene changes in one second ({})",
            format::limit(measurement.comparison, &limit)
        ),
        Quantity::DurationSeconds => format!(
            "lasted {measured} s ({})",
            format::limit(measurement.comparison, &format!("{limit} s"))
        ),
        Quantity::StripePairs => format!(
            "{measured} light-dark pairs of stripes ({})",
            format::limit(measurement.comparison, &limit)
        ),
    }
}

pub(crate) fn area(area: &Area) -> String {
    let (share, limit_digits) = format::against(
        area.share.value() * 100.0,
        area.limit.value() * 100.0,
        format::PERCENT_PLACES,
    );
    let limit = if area.limit == crate::model::Number::from(0) {
        "fails when any pixel exceeds the count".to_owned()
    } else {
        format::limit(area.comparison, &format!("{limit_digits}%"))
    };
    match area.region {
        Region::WholeFrame => format!("{share}% of the frame ({limit})"),
        Region::Window(window) => format!(
            "{share}% of a {} x {} pixel window at column {}, row {} ({limit})",
            window.width, window.height, window.x, window.y
        ),
    }
}

fn viewing(condition: &ViewingCondition) -> Viewing {
    let description = viewing_description(condition);
    match condition {
        ViewingCondition::Default { .. } => Viewing {
            warning: true,
            text: format!(
                "These verdicts assume {description}. WCAG, the Trace proposal and pattern \
                 checks depend on this. Give your screen's size and viewing distance to get \
                 verdicts for the way you watch."
            ),
        },
        ViewingCondition::Stated { .. } => Viewing {
            warning: false,
            text: format!("Viewing condition: {description}, as you stated."),
        },
    }
}

/// The note that the verdicts cover a time range only, which the report and the summary print
/// first. The analysis read the range as a video that begins where the margin before it begins,
/// so the whole file can give another result there, see
/// `docs/adr/0153-a-time-range-is-analysed-with-margins-the-rule-sets-set.md`.
pub(crate) fn time_range_note(range: TimeRange) -> String {
    format!(
        "Only part of the file was checked: from {} to {}, as if the file began at {}. Each \
         verdict covers this time range only. It says nothing about the rest of the file, and a \
         check of the whole file can give another result in this time range.",
        format::time(range.from),
        format::time(range.to),
        format::time(range.from.saturating_sub(range.margin_before))
    )
}

/// The viewing condition in words, for the first screen and for the facts at the end.
pub(crate) fn viewing_description(condition: &ViewingCondition) -> String {
    match condition {
        ViewingCondition::Default {
            display_width_css_px,
            display_height_css_px,
            pattern_viewing_distance_picture_heights,
        } => format!(
            "a {display_width_css_px} x {display_height_css_px} CSS-pixel display that the video \
             fills, with patterns seen from {} picture heights",
            format::number(*pattern_viewing_distance_picture_heights)
        ),
        ViewingCondition::Stated {
            screen_width_mm,
            screen_height_mm,
            viewing_distance_mm,
        } => format!(
            "a {} x {} mm screen seen from {} mm",
            format::grouped(u64::from(*screen_width_mm)),
            format::grouped(u64::from(*screen_height_mm)),
            format::grouped(u64::from(*viewing_distance_mm))
        ),
    }
}

fn rule_set_view(
    rule_set: &RuleSetResult,
    drawn: Drawn,
    stills: &[EncodedStill<'_>],
) -> RuleSetView {
    RuleSetView {
        anchor: anchor(rule_set),
        name: rule_set.name.clone(),
        verdict: verdict(rule_set.verdict),
        notes: notes(rule_set),
        analysis_version: rule_set.analysis_version,
        failures: rule_set
            .failures
            .iter()
            .enumerate()
            .map(|(index, failure)| failure_view(rule_set, index, failure, stills))
            .collect(),
        warnings: rule_set.warnings.iter().map(warning_text).collect(),
        interpretations: rule_set
            .interpretations
            .iter()
            .map(|interpretation| InterpretationView {
                url: format!("{RECORD_BASE}{}", interpretation.record),
                title: interpretation.title.clone(),
                id: interpretation.id.clone(),
            })
            .collect(),
        evidence_notes: rule_set
            .evidence_notes
            .iter()
            .map(|note| InterpretationView {
                url: format!("{RECORD_BASE}{}", note.record),
                title: note.summary.clone(),
                id: note.id.clone(),
            })
            .collect(),
        window: rule_set.window.map(|window| {
            format!(
                "Window of the area limit: {} x {} pixels of the frame.",
                window.width, window.height
            )
        }),
        photometric_model: format!(
            "Light measured with {}.",
            photometric_model(rule_set.photometric_model)
        ),
        timeline: timeline(rule_set, drawn),
        chart: chart(rule_set, drawn),
    }
}

fn warning_text(warning: &Warning) -> String {
    let start = format::time(warning.start);
    let end = format::time(warning.end);
    let clause = &warning.clause;
    match warning.kind {
        WarningKind::ExtendedFlashing => format!(
            "Extended flashing, {start} to {end}: flashing near the limits over a long stretch. \
             The text names it without a limit, so it doesn't change the verdict. Clause: \
             {clause}."
        ),
        WarningKind::RelaxedTier => format!(
            "Relaxed tier, {start} to {end}: the video passes only under the tier of this rule \
             set that allows more flashes for a short time. Clause: {clause}."
        ),
        WarningKind::PatternsAddUp => format!(
            "Patterns that add up, {start} to {end}: no pattern is over the area limit, but \
             together they are. psecheck measures each pattern on its own, so it doesn't change \
             the verdict. Clause: {clause}."
        ),
        WarningKind::UncountedPattern => format!(
            "Uncounted pattern, {start} to {end}: stripes over 25% of the frame were not counted, \
             because they don't continue from one line to the next or cross like a \
             checkerboard. Clause: {clause}."
        ),
        WarningKind::FlowingPattern => format!(
            "Flowing pattern, {start} to {end}: a pattern over 25% of the frame flows smoothly \
             in one direction, which the text exempts. Clause: {clause}."
        ),
        WarningKind::ShortPattern => format!(
            "Short pattern, {start} to {end}: a pattern over 25% of the frame left before it had \
             been on screen for 0.5 s. The text gives no time, and psecheck counts a pattern \
             from 0.5 s on. Clause: {clause}."
        ),
    }
}
fn failure_view(
    rule_set: &RuleSetResult,
    index: usize,
    failure: &Failure,
    stills: &[EncodedStill<'_>],
) -> FailureView {
    let rests_on = failure.rests_on_interpretation.then(|| {
        let titles: Vec<&str> = failure
            .interpretations
            .iter()
            .filter_map(|id| {
                rule_set
                    .interpretations
                    .iter()
                    .find(|interpretation| &interpretation.id == id)
                    .map(|interpretation| interpretation.title.as_str())
            })
            .collect();
        format!(
            "This failure rests on an interpretation alone: {}. Under the lenient reading the \
             video would pass here.",
            titles.join("; ")
        )
    });
    FailureView {
        heading: format!(
            "{}, {} to {}",
            kind_label(failure.kind),
            format::time(failure.start),
            format::time(failure.end)
        ),
        clause: format!("Clause: {}", failure.clause),
        measurements: failure.measurements.iter().map(measurement).collect(),
        area: format!("{}: {}", area_label(failure.kind), area(&failure.area)),
        rests_on,
        stills: stills
            .iter()
            .filter(|encoded| {
                encoded.still.rule_set == rule_set.id && encoded.still.failure == index
            })
            .map(still_view)
            .collect(),
    }
}

fn still_view(encoded: &EncodedStill<'_>) -> StillView {
    let still = encoded.still;
    let outline = still.outline.map(|window| Rectangle {
        x: window.x,
        y: window.y,
        width: window.width.get(),
        height: window.height.get(),
    });
    let caption = if outline.is_some() {
        format!("Frame at {}, flash area outlined", format::time(still.time))
    } else {
        format!("Frame at {}", format::time(still.time))
    };
    StillView {
        data_uri: encoded.data_uri.clone(),
        width: still.image.width.get(),
        height: still.image.height.get(),
        outline,
        caption,
    }
}

/// The horizontal position of `time` on a drawing of the whole video or the time range.
fn x_of(time: Time, drawn: Drawn) -> f64 {
    let total = drawn.end.seconds() - drawn.start.seconds();
    if total > 0.0 {
        ((time.seconds() - drawn.start.seconds()) / total).clamp(0.0, 1.0) * DRAWING_WIDTH
    } else {
        0.0
    }
}

fn coordinate(value: f64) -> String {
    format!("{value:.1}")
}

fn bar(start: Time, end: Time, drawn: Drawn) -> Bar {
    let x = x_of(start, drawn);
    let width = (x_of(end, drawn) - x).max(MIN_BAR_WIDTH);
    Bar {
        x: coordinate(x.min(DRAWING_WIDTH - MIN_BAR_WIDTH)),
        width: coordinate(width),
    }
}

fn timeline(rule_set: &RuleSetResult, drawn: Drawn) -> Timeline {
    let mut entries: Vec<String> = rule_set
        .failures
        .iter()
        .map(|failure| {
            format!(
                "{} to {}: {} fail",
                format::time(failure.start),
                format::time(failure.end),
                kind_label(failure.kind).to_lowercase()
            )
        })
        .collect();
    entries.extend(rule_set.warnings.iter().map(|warning| {
        let kind = match warning.kind {
            WarningKind::ExtendedFlashing => "extended flashing warning",
            WarningKind::RelaxedTier => "relaxed tier warning",
            WarningKind::PatternsAddUp => "patterns that add up warning",
            WarningKind::UncountedPattern => "uncounted pattern warning",
            WarningKind::FlowingPattern => "flowing pattern warning",
            WarningKind::ShortPattern => "short pattern warning",
        };
        format!(
            "{} to {}: {kind}",
            format::time(warning.start),
            format::time(warning.end)
        )
    }));
    Timeline {
        failures: rule_set
            .failures
            .iter()
            .map(|failure| bar(failure.start, failure.end, drawn))
            .collect(),
        warnings: rule_set
            .warnings
            .iter()
            .map(|warning| bar(warning.start, warning.end, drawn))
            .collect(),
        end_label: format::time(drawn.end),
        entries,
    }
}

fn series_class(kind: FailureKind) -> &'static str {
    match kind {
        // No rule set counts patterns, see `counted`, so a pattern has no series of its own.
        FailureKind::LuminanceFlash
        | FailureKind::StationaryPattern
        | FailureKind::ChangingPattern => "series-luminance",
        FailureKind::RedFlash => "series-red",
        FailureKind::SceneChange => "series-scene",
    }
}

fn chart(rule_set: &RuleSetResult, drawn: Drawn) -> Chart {
    let highest_count = rule_set
        .transition_counts
        .iter()
        .map(|stretch| stretch.count)
        .chain(rule_set.count_limits.iter().map(|limit| limit.limit))
        .max()
        .unwrap_or(0);
    let y_max = highest_count.saturating_add(1);
    let y_of = |count: u32| {
        CHART_HEIGHT - f64::from(count) / f64::from(y_max) * (CHART_HEIGHT - CHART_TOP)
    };

    let mut kinds: Vec<FailureKind> = rule_set
        .count_limits
        .iter()
        .map(|limit| limit.kind)
        .chain(
            rule_set
                .transition_counts
                .iter()
                .map(|stretch| stretch.kind),
        )
        .collect();
    kinds.sort_unstable();
    kinds.dedup();

    let series: Vec<Series> = kinds
        .iter()
        .map(|&kind| Series {
            class: series_class(kind),
            label: kind_label(kind).to_owned(),
            points: step_points(&rule_set.transition_counts, kind, drawn, &y_of),
        })
        .collect();
    let counts_scene_changes = kinds.contains(&FailureKind::SceneChange);
    let counts_flashes = kinds.iter().any(|&kind| kind != FailureKind::SceneChange);
    let (title, counted) = match (counts_flashes, counts_scene_changes) {
        (true, true) => (
            "Transition and scene change counts over time",
            "Transitions and scene changes",
        ),
        (false, true) => ("Scene change count over time", "Scene changes"),
        _ => ("Transition count over time", "Transitions"),
    };

    Chart {
        title,
        label: format!("{counted} in the last second over the video, from 0 to {y_max}"),
        series,
        limits: limit_lines(&rule_set.count_limits)
            .into_iter()
            .zip(LIMIT_CLASSES.into_iter().cycle())
            .map(|((limit, label), class)| LimitLine {
                class,
                y: coordinate(y_of(limit)),
                label,
            })
            .collect(),
        y_max,
        end_label: format::time(drawn.end),
        summary: highest(&rule_set.transition_counts),
        scope_note: match rule_set.transition_counts_scope {
            CountScope::WholeVideo => None,
            CountScope::FailuresOnly => Some(
                "The chart shows the count during the failures only. Counts at or below the \
                 limit are not recorded, so the line stays at zero there.",
            ),
        },
    }
}

/// A step line of one kind's count over the video, at zero outside its stretches. Stretches
/// that touch step straight from one count to the next, without dropping to zero between them.
fn step_points(
    stretches: &[CountStretch],
    kind: FailureKind,
    drawn: Drawn,
    y_of: &impl Fn(u32) -> f64,
) -> String {
    let mut own: Vec<&CountStretch> = stretches
        .iter()
        .filter(|stretch| stretch.kind == kind)
        .collect();
    own.sort_by(|first, second| first.start.cmp_exact(second.start));
    let base = coordinate(y_of(0));
    let mut points = vec![format!("0.0,{base}")];
    let mut previous_end: Option<Time> = None;
    for stretch in own {
        let start = coordinate(x_of(stretch.start, drawn));
        let height = coordinate(y_of(stretch.count));
        match previous_end {
            Some(end) if end.cmp_exact(stretch.start) == Ordering::Equal => {}
            Some(end) => {
                let end = coordinate(x_of(end, drawn));
                points.extend([format!("{end},{base}"), format!("{start},{base}")]);
            }
            None => points.push(format!("{start},{base}")),
        }
        let end = coordinate(x_of(stretch.end, drawn));
        points.extend([format!("{start},{height}"), format!("{end},{height}")]);
        previous_end = Some(stretch.end);
    }
    if let Some(end) = previous_end {
        points.push(format!("{},{base}", coordinate(x_of(end, drawn))));
    }
    points.push(format!("{},{base}", coordinate(DRAWING_WIDTH)));
    points.join(" ")
}

/// One line per distinct limit, named after every kind that shares it.
fn limit_lines(limits: &[CountLimit]) -> Vec<(u32, String)> {
    let mut by_value: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    for limit in limits {
        by_value
            .entry(limit.limit)
            .or_default()
            .push(kind_label(limit.kind).to_lowercase());
    }
    by_value
        .into_iter()
        .map(|(value, kinds)| {
            (
                value,
                format!(
                    "Limit for {}: {value}; {} fails",
                    kinds.join(" and "),
                    format::failing(Comparison::MoreThan, &value.to_string())
                ),
            )
        })
        .collect()
}

fn highest(stretches: &[CountStretch]) -> String {
    let highest = stretches
        .iter()
        .fold(None, |best: Option<&CountStretch>, stretch| match best {
            Some(best) if best.count >= stretch.count => Some(best),
            _ => Some(stretch),
        });
    match highest {
        Some(stretch) => format!(
            "Highest count: {} {} in one second, from {} to {}.",
            stretch.count,
            counted(stretch.kind),
            format::time(stretch.start),
            format::time(stretch.end)
        ),
        None => "Nothing was counted.".to_owned(),
    }
}

fn about(report: &Report) -> Vec<Fact> {
    let colour = &report.video.colour;
    let source = match report.viewing_condition {
        ViewingCondition::Default { .. } => "default",
        ViewingCondition::Stated { .. } => "stated",
    };
    let viewing = format!(
        "{source}: {}",
        viewing_description(&report.viewing_condition)
    );
    let mut facts = vec![
        Fact {
            label: "File",
            value: report.input.name.clone(),
        },
        Fact {
            label: "Size",
            value: format!("{} bytes", format::grouped(report.input.size_bytes)),
        },
        Fact {
            label: "SHA3-256 fingerprint",
            value: report.input.sha3_256.to_string(),
        },
        Fact {
            label: "Video",
            value: match report.video.duration {
                Some(duration) => format!(
                    "{} x {} pixels, {} long",
                    report.video.width,
                    report.video.height,
                    format::time(duration)
                ),
                None => format!(
                    "{} x {} pixels; its length was not measured, because decoding stopped after \
                     the time range",
                    report.video.width, report.video.height
                ),
            },
        },
        Fact {
            label: "Colour",
            value: format!(
                "primaries {}, transfer {}, matrix {}, {} range",
                colour.primaries, colour.transfer, colour.matrix, colour.range
            ),
        },
        Fact {
            label: "Viewing condition",
            value: viewing,
        },
        Fact {
            label: "Written by",
            value: format!("psecheck {}", report.tool_version),
        },
        Fact {
            label: "Report format",
            value: format!("JSON schema version {SCHEMA_VERSION}"),
        },
    ];
    if let Some(range) = report.time_range {
        facts.insert(
            4,
            Fact {
                label: "Time range checked",
                value: format!(
                    "{} to {}, read from {} before it to {} after it",
                    format::time(range.from),
                    format::time(range.to),
                    format::duration(range.margin_before),
                    format::duration(range.margin_after)
                ),
            },
        );
    }
    facts
}
