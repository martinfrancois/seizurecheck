//! What the HTML template shows, as ready strings and drawing coordinates. Every value that
//! comes from the caller stays a plain string here; the template escapes it.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::fmt::{self, Write as _};
use std::num::{NonZeroU32, NonZeroU64};
use std::sync::OnceLock;

use askama::Template;

use super::StillData;
use super::ahead::Picture;

use super::brief;
use super::format;
use super::map::{self, MapFrame, MapView};
use super::marks::{self, Mark, MarkPicture};
use super::palette::{DARK, LIGHT, OUTLINE_INNER, OUTLINE_OUTER, Theme};
use crate::model::{
    Area, Comparison, CountEffect, CountLimit, CountScope, CountStretch, Curve, DroppedPictures,
    EmptyFrameSlots, Failure, FailureKind, FoundIn, Interpretation, LargestFlashArea, Limit,
    Measurement, Number, PatternFound, PhotometricModel, Quantity, Region, Report, RuleSetKind,
    RuleSetResult, SCHEMA_VERSION, SolidAngle, StartLeftOut, StripePeriod, Time, TimeRange,
    UncountedPixels, UnstatedLength, Verdict, Video, ViewingCondition, Warning, WarningKind,
    WindowSize,
};
use crate::not_covered::{NotCovered, NotCoveredId};

/// The Git reference the links into the repository point at, so the report can link each
/// interpretation to its record and every report to the page of what a pass does not cover. `cargo xtask dist` sets `SEIZURECHECK_RECORDS_AT` to the release tag
/// of the version it builds, so a release links the records as that version had them. Any other
/// build has no tag of its own and links `main`. Why:
/// `docs/adr/0161-a-release-links-the-decision-records-at-its-tag.md`.
const RECORDS_AT: &str = match option_env!("SEIZURECHECK_RECORDS_AT") {
    Some(reference) => reference,
    None => "main",
};

/// The address of `file`, a path from the repository root, at [`RECORDS_AT`].
pub(crate) fn repository_url(file: &str) -> String {
    format!("{}/blob/{RECORDS_AT}/{file}", env!("CARGO_PKG_REPOSITORY"))
}

/// How transitions, which the measurements count, make flashes, which the standards speak of.
pub(crate) const TRANSITIONS_MAKE_FLASHES: &str = "Two transitions, one up and one down in \
    luminance or into and out of saturated red, make one flash.";

/// Width of the drawing area of the timeline and the chart, in SVG units.
const DRAWING_WIDTH: f64 = 1000.0;

/// Height of the chart's drawing area and its margin at the top, in SVG units.
const CHART_HEIGHT: f64 = 200.0;
const CHART_TOP: f64 = 10.0;

/// The narrowest bar on the timeline, so that a failure of one instant stays visible.
const MIN_BAR_WIDTH: f64 = 3.0;

/// A still frame with its PNG ready to embed.
pub(crate) struct EncodedStill<'report> {
    pub(crate) rule_set: &'report str,
    pub(crate) failure: usize,
    pub(crate) time: Time,
    pub(crate) width: NonZeroU32,
    pub(crate) height: NonZeroU32,
    pub(crate) outline: Option<crate::model::Window>,
    pub(crate) data_uri: StillData,
    pub(crate) source: Option<&'report crate::SourceSample>,
}

#[derive(Template)]
#[template(path = "report.html")]
pub(crate) struct Page {
    presentation: Option<String>,
    title: String,
    counts: String,
    flashes: &'static str,
    interpretations: String,
    time_range: Option<String>,
    start_left_out: Option<String>,
    dropped_pictures: Option<String>,
    empty_frame_slots: Option<String>,
    unstated_length: Option<String>,
    not_covered: PassLimits,
    summary: Vec<SummaryRow>,
    viewing: Viewing,
    rule_sets: Vec<RuleSetView>,
    /// The side of a sample in the legend of a flash map.
    map_sample: u32,
    about: Vec<Fact>,
    light: Theme,
    dark: Theme,
    outline_outer: &'static str,
    outline_inner: &'static str,
    drawing_width: String,
    chart_height: String,
    start_label: String,
}

/// What a pass does not cover: what seizurecheck does not check yet, and the page that lists every
/// known case.
struct PassLimits {
    /// What seizurecheck does not check yet, as one sentence, or nothing when it checks everything.
    not_checked: Option<String>,
    /// The address of the page.
    url: String,
}

struct SummaryRow {
    anchor: String,
    name: String,
    verdict: VerdictView,
    /// The stricter sides every failure rests on, as [`stricter_sides`] says, as a sentence.
    stricter_side: Option<String>,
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
    edition: String,
    verdict: VerdictView,
    /// The stricter sides every failure rests on, as [`stricter_sides`] says, as a sentence.
    stricter_side: Option<String>,
    notes: Vec<&'static str>,
    analysis_version: u32,
    failures: Vec<FailureView>,
    warnings: Vec<WarningView>,
    interpretations: Vec<InterpretationView>,
    evidence_notes: Vec<InterpretationView>,
    window: Option<String>,
    photometric_model: String,
    /// Where the counted transitions lie, when the rule set counted some.
    flash_map: Option<MapView>,
    timeline: Timeline,
    /// How large the flash areas came that stayed within the area limit.
    largest_flash_areas: Vec<String>,
    chart: Chart,
}

/// A link from a failure or warning to the section of the fixing page for its kind.
struct FixingLink {
    url: String,
    label: &'static str,
}

struct WarningView {
    text: String,
    fixing: FixingLink,
}

struct FailureView {
    heading: String,
    /// What to change so this kind of failure passes.
    fixing: FixingLink,
    clause: String,
    /// Which measurement of an interlaced file found the failure, when both were made.
    found_in: Option<&'static str>,
    /// The display the failure was measured on, for a file measured on several.
    measured_with: Option<String>,
    recommendation: Option<&'static str>,
    limit: Option<String>,
    measurements: Vec<String>,
    area: String,
    /// What the pattern check found, for a pattern failure.
    found: Vec<String>,
    /// Which interpretations the failure rests on, as [`lenient_readings`] says.
    lenient: String,
    /// What the failure relies on besides what its rule set relies on for every failure.
    relies_on: Option<String>,
    stills: Vec<StillView>,
    mark: Option<MarkView>,
}

/// What the page says of the pixels over the limit of one failure, which can come after the page was
/// made.
struct MarkView {
    failure: Failure,
    picture: MarkPicture,
    /// The marked picture as the page shows it, once it was asked for.
    still: OnceLock<StillView>,
}

impl MarkView {
    /// Waits for the marked picture. `None` when there is none. An error when it came after the
    /// report was accepted and its outline is outside it.
    fn still(&self) -> Result<Option<&StillView>, fmt::Error> {
        let Ok(marked) = self.picture.wait() else {
            return Ok(None);
        };
        if !marked.holds_its_outline() {
            return Err(fmt::Error);
        }
        let view = || marks::view(marked, &self.failure);
        Ok(Some(self.still.get_or_init(view)))
    }
}

impl FailureView {
    /// The still frames and the marked picture in the order of the page. Waits for the marked one.
    fn pictures(&self) -> Result<Vec<&StillView>, fmt::Error> {
        let mut pictures: Vec<&StillView> = self.stills.iter().collect();
        let marked = self.mark.as_ref().map(MarkView::still).transpose()?;
        if let Some(marked) = marked.flatten() {
            // Beside the still of the same frame, which comes first.
            pictures.insert(pictures.len().min(1), marked);
        }
        Ok(pictures)
    }

    /// Why no picture marks the pixels over the limit. Waits for the marked picture.
    fn not_marked(&self) -> Option<String> {
        let reason = self.mark.as_ref()?.picture.wait().as_ref().err()?;
        Some(reason.in_words())
    }
}

pub(super) struct StillView {
    pub(super) data_uri: Picture,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) outline: Option<Rectangle>,
    pub(super) caption: String,
}

pub(super) struct Rectangle {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

impl From<crate::model::Window> for Rectangle {
    fn from(window: crate::model::Window) -> Self {
        Self {
            x: window.x,
            y: window.y,
            width: window.width.get(),
            height: window.height.get(),
        }
    }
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

/// One dash pattern per limit line, so a chart with several limits tells them apart. A chart
/// has one line per value, and the NHK/JBA guideline, with the most values, has three. A fourth
/// line would reuse the first pattern rather than go missing.
const LIMIT_CLASSES: [&str; 3] = ["limit-first", "limit-second", "limit-third"];

struct Fact {
    label: &'static str,
    value: String,
}

fn presentation_note(presentation: &crate::model::PresentationReport) -> String {
    use crate::model::PresentationIntervalOrigin;
    let origin = match presentation.interval_origin {
        PresentationIntervalOrigin::AviStreamHeader => "AVI stream header",
        PresentationIntervalOrigin::Mpeg2Sequence => "MPEG-2 sequence",
        PresentationIntervalOrigin::H264Vui => "H.264 sequence timing",
        PresentationIntervalOrigin::MxfEditRate => "MXF track edit rate",
        PresentationIntervalOrigin::Mp4SampleTable => "MP4 sample table",
        PresentationIntervalOrigin::CallerDeclared => "caller declaration",
    };
    let stopped = presentation.stopped.as_ref().map_or_default(|stopped| {
        format!(
            " The fields were measured up to {} only, where the model stopped: {}.",
            format::time(stopped.at),
            stopped.reason
        )
    });
    format!(
        "Each rule set was measured on the frames as decoded and on the fields, and fails when \
         either fails. {} {} source pictures; {} presentation samples. Duration provenance: \
         {}.{stopped}",
        presentation.assumption, presentation.source_pictures, presentation.samples, origin
    )
}

impl Page {
    /// The still frames in the order the template prints them. The marked pictures are not among
    /// them: each is encoded already.
    pub(super) fn pictures(&self) -> impl Iterator<Item = &Picture> {
        self.rule_sets
            .iter()
            .flat_map(|rule_set| &rule_set.failures)
            .flat_map(|failure| &failure.stills)
            .map(|still| &still.data_uri)
    }

    pub(crate) fn new(
        report: &Report,
        stills: &[EncodedStill<'_>],
        marks: &[Mark],
        map_frame: Option<&MapFrame>,
    ) -> Self {
        let first_map = report
            .rule_sets
            .iter()
            .position(|rule_set| rule_set.flash_map.is_some());
        let drawn = Drawn::of(report);
        let mut stills_by_failure: HashMap<(&str, usize), Vec<&EncodedStill<'_>>> =
            HashMap::with_capacity(stills.len());
        for encoded in stills {
            stills_by_failure
                .entry((encoded.rule_set, encoded.failure))
                .or_default()
                .push(encoded);
        }
        let marks: HashMap<(&str, usize), &Mark> = marks
            .iter()
            .map(|mark| ((mark.rule_set.as_str(), mark.failure), mark))
            .collect();
        Self {
            title: format!("seizurecheck report: {}", report.input.name),
            presentation: report
                .presentation
                .as_ref()
                .map(presentation_note)
                .or_else(|| {
                    let mut entries = report.not_covered.iter();
                    entries
                        .find(|entry| entry.id() == NotCoveredId::FlashesBetweenFields)
                        .and_then(NotCovered::reason)
                        .map(str::to_owned)
                }),
            counts: counts(&report.rule_sets),
            flashes: TRANSITIONS_MAKE_FLASHES,
            interpretations: interpretation_count(report.interpretation_count),
            time_range: report.time_range.as_ref().map(time_range_note),
            start_left_out: report
                .video
                .start_left_out
                .as_ref()
                .map(|start| format!("Left out: {}", start_left_out_note(start))),
            dropped_pictures: report.video.dropped_pictures.as_ref().map(|dropped| {
                let note = dropped_pictures_note(
                    dropped,
                    &report.video.codec,
                    report.time_range.is_some(),
                );
                format!("Left out: {note}")
            }),
            empty_frame_slots: report
                .video
                .empty_frame_slots
                .as_ref()
                .map(empty_frame_slots_note),
            unstated_length: report
                .video
                .unstated_length
                .as_ref()
                .map(unstated_length_note),
            not_covered: PassLimits {
                not_checked: not_checked(&report.not_checked()),
                url: repository_url(&report.what_a_pass_does_not_cover),
            },
            summary: report.rule_sets.iter().map(summary_row).collect(),
            viewing: viewing(&report.viewing_condition),
            rule_sets: report
                .rule_sets
                .iter()
                .enumerate()
                .map(|(index, rule_set)| RuleSetView {
                    flash_map: rule_set.flash_map.as_ref().map(|flash_map| {
                        map::view(flash_map, report, map_frame, first_map == Some(index))
                    }),
                    ..rule_set_view(rule_set, drawn, report, &stills_by_failure, &marks)
                })
                .collect(),
            map_sample: map::SAMPLE,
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
                end: report
                    .video
                    .loop_duration
                    .or(report.video.duration)
                    .unwrap_or(zero),
            },
        }
    }
}

/// How many rule sets were checked, and how many of them fail and pass, for example "6 rule sets
/// checked: 6 fail, 0 pass."
pub(crate) fn counts<'a>(rule_sets: impl IntoIterator<Item = &'a RuleSetResult>) -> String {
    let verdicts: Vec<Verdict> = rule_sets
        .into_iter()
        .map(|rule_set| rule_set.verdict)
        .collect();
    let fails = verdicts
        .iter()
        .filter(|verdict| **verdict == Verdict::Fail)
        .count();
    let passes = verdicts.len() - fails;
    let checked = if verdicts.len() == 1 {
        "rule set checked"
    } else {
        "rule sets checked"
    };
    let fail_word = if fails == 1 { "fails" } else { "fail" };
    let pass_word = if passes == 1 { "passes" } else { "pass" };
    format!(
        "{} {checked}: {fails} {fail_word}, {passes} {pass_word}.",
        verdicts.len()
    )
}

/// The note on the slots of the frame rate's grid that hold no frame.
pub(crate) fn empty_frame_slots_note(slots: &EmptyFrameSlots) -> String {
    let rate = format::decimal(slots.frame_rate.frames_per_second(), format::NUMBER_PLACES);
    let slots_in_words = if slots.count == 1 {
        format!(
            "one slot of that grid holds no frame, at {}",
            format::time(slots.first)
        )
    } else {
        format!(
            "{} slots of that grid hold no frame, the first at {} and the last at {}",
            format::grouped(slots.count),
            format::time(slots.first),
            format::time(slots.last)
        )
    };
    format!(
        "The frames sit on the grid of {rate} frames per second, and {slots_in_words}. Each such \
         slot lost its frame, or shows the frame before it for longer. A file can lose a frame \
         and still decode without an error, and a lost frame can be one that flashes, so a pass \
         says nothing about these slots."
    )
}

/// The note on the pictures FFmpeg dropped inside a video, to follow "Left out". `codec` is FFmpeg's
/// name for the codec of the video. `in_range` says whether the verdicts cover a time range of the
/// video alone.
pub(crate) fn dropped_pictures_note(
    dropped: &DroppedPictures,
    codec: &str,
    in_range: bool,
) -> String {
    let one = dropped.count == 1;
    let pictures = if one {
        "1 picture".to_owned()
    } else {
        format!("{} pictures", format::grouped(dropped.count))
    };
    let at = if dropped.places == 1 {
        format!(
            "at {}, where the video goes on with a new sequence",
            format::time(dropped.first)
        )
    } else {
        format!(
            "at {} places where the video goes on with a new sequence, the first at {} and the last \
             at {}",
            format::grouped(dropped.places),
            format::time(dropped.first),
            format::time(dropped.last)
        )
    };
    let (them, what) = if one {
        (
            "it",
            "It predicts from a picture before that place or still waited",
        )
    } else if dropped.places == 1 {
        (
            "them",
            "They predict from pictures before that place or still waited",
        )
    } else {
        (
            "them",
            "They predict from pictures before such a place or still waited",
        )
    };
    let marked = if codec == "vvc" {
        " The number can include pictures that the stream marks as not to be shown, a mark \
         seizurecheck does not read."
    } else {
        ""
    };
    let counted = if in_range {
        " The count starts at the start of the video, not at the start of the time range."
    } else {
        ""
    };
    format!(
        "{pictures} that FFmpeg dropped {at}, as a file has where it joins two recordings. {what} \
         to be shown when it came.{marked} A player may show {them}, and the verdicts say nothing \
         about {them}.{counted}"
    )
}

/// The note on the start of a video that was left out of the analysis, to follow "Left out".
pub(crate) fn start_left_out_note(start: &StartLeftOut) -> String {
    if !start.certain {
        return "possibly pictures at the start of the video. seizurecheck cannot tell whether FFmpeg \
                left some out. It leaves out pictures that predict from pictures the file does not \
                hold, as in a recording cut out of a longer stream. The verdicts say nothing about \
                such pictures."
            .to_owned();
    }
    let what = start.length.map_or_else(
        || "the start of the video".to_owned(),
        |length| format!("the first {} of the video", format::time(length)),
    );
    format!(
        "{what}, which predicts from pictures the file does not hold, as in a recording cut out \
         of a longer stream. The verdicts say nothing about it. They cover only frames after it, \
         and the times count from the first of those."
    )
}

/// The note on a video stream with no verified total length or frame count.
pub(crate) fn unstated_length_note(unstated: &UnstatedLength) -> String {
    const LENGTH: &str =
        "seizurecheck has no verified total length or frame count for the selected video stream.";
    match unstated.missing_at_the_end {
        None => format!(
            "{LENGTH} A file cut at a frame boundary can look complete. A pass says nothing \
             about frames after its end."
        ),
        Some(missing) => {
            let frames = if missing == 1 {
                "one frame".to_owned()
            } else {
                format!("{} frames", format::grouped(missing))
            };
            format!(
                "{LENGTH} The order its frames are shown in skips {frames} near its end, so the \
                 file was cut. A pass says nothing about the missing frames or any after them."
            )
        }
    }
}

/// What seizurecheck does not check yet, as one sentence, or nothing when it checks everything.
fn not_checked(items: &[&str]) -> Option<String> {
    let (last, rest) = items.split_last()?;
    let named = if rest.is_empty() {
        (*last).to_owned()
    } else {
        format!("{} and {last}", rest.join(", "))
    };
    Some(format!(
        "seizurecheck does not check {named} yet, so a pass says nothing about them. These are not \
         the only cases a pass does not cover."
    ))
}

/// The photometric model as a reader needs it: which curve and how bright.
pub(crate) fn photometric_model(model: PhotometricModel) -> String {
    let peak = format::grouped(u64::from(model.peak_cd_m2));
    match model.curve {
        Curve::Srgb => format!("the sRGB curve, white at {peak} cd/m2"),
        Curve::Bt1886 => format!("a BT.1886 display, white at {peak} cd/m2"),
        Curve::OfcomTable => format!("Ofcom's voltage table, white at {peak} cd/m2"),
        Curve::Gamma22 => format!("a display with a gamma of 2.2, white at {peak} cd/m2"),
        Curve::Gamma28 => format!("a display with a gamma of 2.8, white at {peak} cd/m2"),
        Curve::PngGamma => format!(
            "a display with {}, white at {peak} cd/m2",
            format::png_power(model.stated_gamma)
        ),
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
    if !rule_set.pattern_rule {
        notes.push("The text has no pattern rule, so this verdict says nothing about patterns.");
    }
    if rule_set.id == "wcag-2-2-sc-2-3-1" {
        notes.push("Success Criterion 2.3.1, Level A. 2.3.2 and 2.2.2 are not checked.");
    }
    notes.extend(verdict_under_lenient_readings(rule_set));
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
            let limit = limit(first).map_or_else(String::new, |limit| format!("{limit}; "));
            format!(
                "{}: {limit}{}, over {}, from {} to {}.{more}",
                kind_label(first.kind),
                first
                    .measurements
                    .iter()
                    .map(|measurement| measurement_against(measurement, Some(&first.limit)))
                    .collect::<Vec<_>>()
                    .join(", "),
                failure_area(first),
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
        // The list of verdicts names each rule set as the summary does; its section gives the
        // full name.
        name: rule_set.short_name.clone(),
        verdict: verdict(rule_set.verdict),
        stricter_side: stricter_sides_sentence(rule_set),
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

/// A link to the fixing page's section for a failure or warning kind. The anchor is the heading's
/// GitHub anchor, and a test checks that every kind's anchor is a heading of the page.
fn fixing_link(anchor: &str, label: &'static str) -> FixingLink {
    FixingLink {
        url: format!("{}#{anchor}", crate::fixing_a_failure_url()),
        label,
    }
}

fn failure_fixing(kind: FailureKind) -> FixingLink {
    let (anchor, label) = match kind {
        FailureKind::LuminanceFlash => ("luminance-flashes", "luminance flashes"),
        FailureKind::RedFlash => ("red-flashes", "red flashes"),
        FailureKind::SceneChange => ("scene-changes", "scene changes"),
        FailureKind::StationaryPattern => ("stationary-patterns", "a stationary pattern"),
        FailureKind::ChangingPattern => ("changing-patterns", "a changing pattern"),
    };
    fixing_link(anchor, label)
}

fn warning_fixing(kind: WarningKind) -> FixingLink {
    let (anchor, label) = match kind {
        WarningKind::ExtendedFlashing => ("extended-flashing", "extended flashing"),
        WarningKind::MovingFlash => (
            "possible-flash-on-a-moving-object",
            "a possible flash on a moving object",
        ),
        WarningKind::LargeInView => (
            "large-flash-within-the-area-limit",
            "a large flash within the area limit",
        ),
        WarningKind::RelaxedTier => ("relaxed-tier", "the relaxed tier"),
        WarningKind::PatternsAddUp => ("patterns-that-add-up", "patterns that add up"),
        WarningKind::UncountedPattern => ("uncounted-pattern", "an uncounted pattern"),
        WarningKind::FlowingPattern => ("flowing-pattern", "a flowing pattern"),
        WarningKind::ShortPattern => ("short-pattern", "a short pattern"),
    };
    fixing_link(anchor, label)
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

/// What a failure's area is the area of, which its limit decides.
fn area_label(limit: &Limit) -> &'static str {
    match limit {
        Limit::FlashLimit
        | Limit::RelaxedFlashes
        | Limit::RelaxedDuration { .. }
        | Limit::MovingFlashes => "Flash area",
        Limit::RelaxedStrength { .. } => "Area with a stronger run",
        Limit::SceneChanges => "Largest scene change",
        Limit::PatternArea => "Pattern area",
    }
}

/// The limit a failure broke, in a sentence such as "Limit: the flashes of the relaxed tier", or
/// nothing for the flash limit, the limit on scene changes and the area of a pattern, which the
/// measurements name already.
pub(crate) fn limit(failure: &Failure) -> Option<String> {
    match &failure.limit {
        Limit::FlashLimit | Limit::SceneChanges | Limit::PatternArea => None,
        Limit::RelaxedFlashes => Some("Limit: the flashes of the relaxed tier".to_owned()),
        Limit::MovingFlashes => Some("Limit: flashes that move across the picture".to_owned()),
        Limit::RelaxedStrength {
            change_cd_m2,
            comparison,
            darker_state_share,
        } => {
            let change = format!("{change_cd_m2} cd/m2");
            let mut text = format!(
                "Limit: the strength of the relaxed tier, a run of {}",
                format::failing(*comparison, &change)
            );
            if let Some(share) = darker_state_share {
                let _ = write!(
                    text,
                    ", or from a darker state of {} cd/m2 on, a run of {}",
                    share.from_cd_m2,
                    format::failing(
                        *comparison,
                        &format!(
                            "{}/{} of the darker state",
                            share.numerator, share.denominator
                        )
                    )
                );
            }
            Some(text)
        }
        Limit::RelaxedDuration {
            first_transition,
            last_transition,
        } => Some(format!(
            "Limit: the duration of the relaxed tier, flashing from {} to {}",
            format::time(*first_transition),
            format::time(*last_transition)
        )),
    }
}

/// What the HTML report says of a clause that is a recommendation.
pub(crate) const RECOMMENDATION: &str =
    "The clause is a recommendation; seizurecheck reports a pattern over its limits as a failure.";

pub(crate) fn measurement(measurement: &Measurement) -> String {
    measurement_against(measurement, None)
}

/// A measurement against its limit, and the limit the failure broke where the caller knows it.
/// Under the strength or the duration limit of a relaxed tier the transitions count is the one
/// above which the tier applies, which no count limit of its own caps, so it reads
/// "(more than 6)": above 6 the tier applies, and the strength or the duration decides.
fn measurement_against(measurement: &Measurement, broken: Option<&Limit>) -> String {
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
        Quantity::TransitionsInOneSecond => {
            let against = match broken {
                Some(Limit::RelaxedStrength { .. } | Limit::RelaxedDuration { .. }) => {
                    format::failing(measurement.comparison, &limit)
                }
                _ => format::limit(measurement.comparison, &limit),
            };
            format!("{measured} transitions in one second ({against})")
        }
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
    area_against(area, |limit| {
        if area.limit == crate::model::Number::from(0) {
            "fails when any pixel exceeds the count".to_owned()
        } else {
            format::limit(area.comparison, limit)
        }
    })
}

/// The area of a failure. The area of a scene change is the share of the frame that made a frame
/// one, and the count of scene changes is what fails, so its words say what the share does.
fn failure_area(failure: &Failure) -> String {
    match failure.limit {
        Limit::SceneChanges => area_against(&failure.area, |limit| {
            format!("{limit} or more makes a frame a scene change")
        }),
        Limit::FlashLimit
        | Limit::RelaxedFlashes
        | Limit::RelaxedStrength { .. }
        | Limit::RelaxedDuration { .. }
        | Limit::MovingFlashes
        | Limit::PatternArea => area(&failure.area),
    }
}

/// The area of a warning and its area limit. A warning changes no verdict, so the words
/// leave out which values fail, which next to a pass would read as a failure.
fn warning_area(area: &Area) -> String {
    area_against(area, |limit| format!("the area limit is {limit}"))
}

/// The area's share and region, with `limit_words` given the limit in percent in parentheses.
fn area_against(area: &Area, limit_words: impl Fn(&str) -> String) -> String {
    let (share, limit_digits) = format::against(
        area.share.value() * 100.0,
        area.limit.value() * 100.0,
        format::PERCENT_PLACES,
    );
    let limit = limit_words(&format!("{limit_digits}%"));
    match area.region {
        Region::WholeFrame => format!("{share}% of the frame ({limit})"),
        Region::Window(window) if window.pixels() < area.region_pixels => format!(
            "{share}% of the {} pixels in the full window ({limit}). The visible part covers \
             {} x {} pixels inside the frame at column {}, row {}",
            format::grouped(area.region_pixels),
            window.width,
            window.height,
            window.x,
            window.y
        ),
        Region::Window(window) => format!(
            "{share}% of {} {} x {} pixel window at column {}, row {} ({limit})",
            format::indefinite_article(window.width.get()),
            window.width,
            window.height,
            window.x,
            window.y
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
        ViewingCondition::ShownAt { .. } => Viewing {
            warning: false,
            text: format!(
                "Viewing condition: {description}. The size is as you stated; the distances \
                 are those of the default."
            ),
        },
    }
}

/// The note that the verdicts cover a time range only, which the report prints near its top and
/// the summary right after its first line. The analysis read the range as a video that begins where the margin before it begins.
/// A flash failure in the range is the whole file's, but a warning or a pattern result at an edge
/// of the range can differ, see
/// `docs/adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md`.
pub(crate) fn time_range_note(range: &TimeRange) -> String {
    time_range_sentences(range).join(" ")
}

/// The sentences of [`time_range_note`], for the summary to print one per line.
pub(crate) fn time_range_sentences(range: &TimeRange) -> [String; 4] {
    [
        format!(
            "Only part of the file was checked: from {} to {}{}.",
            format::time(range.from),
            format::time(range.to),
            range.end_in_words()
        ),
        format!(
            "seizurecheck read from {}, so that the flashes and patterns just before the range \
             count.",
            format::time(range.from.saturating_sub(range.margin_before))
        ),
        "Each verdict covers this time range only and says nothing about the rest of the file."
            .to_owned(),
        "A check of the whole file can give another result in this time range.".to_owned(),
    ]
}

/// The part of the file that `range` leaves out, for the list of what a pass does not cover.
pub(crate) fn outside_the_time_range(range: &TimeRange) -> String {
    format!(
        "the file outside the time range that was checked, {} to {}{}",
        format::time(range.from),
        format::time(range.to),
        range.end_in_words()
    )
}

/// The viewing condition in words, for the first screen and for the facts at the end.
pub(crate) fn viewing_description(condition: &ViewingCondition) -> String {
    match condition {
        ViewingCondition::Default {
            display_width_css_px,
            display_height_css_px,
            pattern_nearest_viewing_distance_picture_heights,
            pattern_farthest_viewing_distance_picture_heights,
        } => format!(
            "a {display_width_css_px} x {display_height_css_px} CSS-pixel display that the video \
             fills, with patterns seen from {} to {} picture heights",
            format::number(*pattern_nearest_viewing_distance_picture_heights),
            format::number(*pattern_farthest_viewing_distance_picture_heights)
        ),
        ViewingCondition::Stated { .. } => format!("a screen of {}", brief::stated(condition)),
        ViewingCondition::ShownAt {
            pattern_nearest_viewing_distance_css_px,
            pattern_farthest_viewing_distance_css_px,
            ..
        } => format!(
            "the video {} on a web page, with patterns seen from {} to {} CSS pixels away",
            brief::shown_at(condition),
            format::grouped(u64::from(*pattern_nearest_viewing_distance_css_px)),
            format::grouped(u64::from(*pattern_farthest_viewing_distance_css_px))
        ),
    }
}

/// What the default viewing condition assumes, as a clause that follows "Assumed:", with the
/// viewing distances of patterns when `patterns` is true, or `None` for a stated one.
pub(crate) fn viewing_assumption(condition: &ViewingCondition, patterns: bool) -> Option<String> {
    match condition {
        ViewingCondition::Default {
            display_width_css_px,
            display_height_css_px,
            pattern_nearest_viewing_distance_picture_heights,
            pattern_farthest_viewing_distance_picture_heights,
        } => {
            let display = format!(
                "the video fills a {display_width_css_px} x {display_height_css_px} CSS-pixel \
                 display"
            );
            Some(if patterns {
                format!(
                    "{display}; patterns are seen from {} to {} picture heights",
                    format::number(*pattern_nearest_viewing_distance_picture_heights),
                    format::number(*pattern_farthest_viewing_distance_picture_heights)
                )
            } else {
                display
            })
        }
        ViewingCondition::Stated { .. } | ViewingCondition::ShownAt { .. } => None,
    }
}

/// How many interpretations the verdicts rest on, such as "The verdicts rest on 51
/// interpretations, each listed under its rule set."
fn interpretation_count(count: u64) -> String {
    let noun = if count == 1 {
        "interpretation"
    } else {
        "interpretations"
    };
    format!("The verdicts rest on {count} {noun}, each listed under its rule set.")
}

fn rule_set_view(
    rule_set: &RuleSetResult,
    drawn: Drawn,
    report: &Report,
    stills_by_failure: &HashMap<(&str, usize), Vec<&EncodedStill<'_>>>,
    marks: &HashMap<(&str, usize), &Mark>,
) -> RuleSetView {
    RuleSetView {
        anchor: anchor(rule_set),
        name: rule_set.name.clone(),
        edition: rule_set.edition.clone(),
        verdict: verdict(rule_set.verdict),
        stricter_side: stricter_sides_sentence(rule_set),
        notes: notes(rule_set),
        analysis_version: rule_set.analysis_version,
        failures: rule_set
            .failures
            .iter()
            .enumerate()
            .map(|(index, failure)| {
                failure_view(rule_set, index, failure, report, stills_by_failure, marks)
            })
            .collect(),
        warnings: rule_set
            .warnings
            .iter()
            .map(|warning| WarningView {
                text: warning_text(warning),
                fixing: warning_fixing(warning.kind),
            })
            .collect(),
        interpretations: rule_set
            .interpretations
            .iter()
            .map(|interpretation| InterpretationView {
                url: repository_url(&interpretation.record),
                title: in_this_report(&interpretation.title),
                id: interpretation.id.clone(),
            })
            .collect(),
        evidence_notes: rule_set
            .evidence_notes
            .iter()
            .map(|note| InterpretationView {
                url: repository_url(&note.record),
                title: note.summary.clone(),
                id: note.id.clone(),
            })
            .collect(),
        window: rule_set
            .window
            .map(|window| window_text(window, &rule_set.other_windows)),
        photometric_model: displays_in_words(rule_set),
        flash_map: None,
        timeline: timeline(rule_set, drawn),
        largest_flash_areas: rule_set
            .largest_flash_areas
            .iter()
            .flatten()
            .map(largest_flash_area)
            .collect(),
        chart: chart(rule_set, drawn),
    }
}

/// Each window of the area limit and the field it holds.
fn window_text(window: WindowSize, other_windows: &[WindowSize]) -> String {
    let describe = |size: &WindowSize| {
        format!(
            "{} x {} pixels of the frame, holding a 10 degree field of {} pixels",
            size.width,
            size.height,
            format::grouped(size.field_pixels.get())
        )
    };
    match other_windows {
        [] => format!(
            "Window of the area limit: {} that the limit is a share of.",
            describe(&window)
        ),
        others => format!(
            "Windows of the area limit: {}. The limit is a share of each field. A frame fails \
             when it fails in any of them.",
            std::iter::once(&window)
                .chain(others)
                .map(describe)
                .collect::<Vec<_>>()
                .join(" and ")
        ),
    }
}

/// The shares of the frame an uncounted pattern was dropped for, each reason on its own.
fn uncounted_shares(uncounted: UncountedPixels, warning_area: &Area) -> String {
    format!(
        " Of the frame, {}% had stripes that don't continue from one line to the next, and {}% \
         stripes that cross like a checkerboard.",
        percent_of_region(uncounted.incoherent_pixels, warning_area),
        percent_of_region(uncounted.checkerboard_pixels, warning_area)
    )
}

/// `pixels` as a percentage of the area's region, in the places of the report's percentages.
fn percent_of_region(pixels: u32, area: &Area) -> String {
    let share = Number::ratio(u64::from(pixels) * 100, area.region_pixels.max(1));
    format::against(share.value(), 0.0, format::PERCENT_PLACES).0
}

/// The largest flash area of one kind, when, and what its pixels had, without a word that reads as
/// a failure.
pub(crate) fn largest_flash_area(largest: &LargestFlashArea) -> String {
    format!(
        "Largest area of {} within the area limit: {} at {}. These pixels had more transitions in \
         one second than the flash limit allows.",
        kind_label(largest.kind).to_lowercase(),
        warning_area(&largest.area),
        format::moment(largest.at)
    )
}

/// How much of the view a flash within the area limit covers, in a sentence of its own.
fn large_in_view(angle: SolidAngle) -> String {
    let (steradians, limit) = solid_angle(angle);
    format!(
        " On the screen and from the nearest distance this report assumes, it covers {steradians} sr \
         of the view. The consensus of 2005 that allows a quarter of the screen also gives {limit} \
         sr."
    )
}

/// The solid angle and its limit in steradians, on the side of the limit it is on.
pub(crate) fn solid_angle(angle: SolidAngle) -> (String, String) {
    format::against(angle.steradians.value(), angle.limit_steradians.value(), 3)
}

pub(crate) fn warning_text(warning: &Warning) -> String {
    let start = format::moment(warning.start);
    let end = format::moment(warning.end);
    let clause = &warning.clause;
    let label = match warning.kind {
        WarningKind::ExtendedFlashing => "Area near the limit",
        WarningKind::MovingFlash => "Lit area that comes and goes",
        WarningKind::LargeInView
        | WarningKind::RelaxedTier
        | WarningKind::PatternsAddUp
        | WarningKind::UncountedPattern
        | WarningKind::FlowingPattern
        | WarningKind::ShortPattern => "Area",
    };
    let over = format!("{label}: {}.", warning_area(&warning.area));
    let text = match warning.kind {
        WarningKind::ExtendedFlashing => format!(
            "Extended flashing, {start} to {end}: flashing near the limits over a long stretch. \
             The text names it without a limit, so it doesn't change the verdict. Clause: \
             {clause}."
        ),
        WarningKind::MovingFlash => format!(
            "Possible flash on a moving object, {start} to {end}: the lit area of the picture comes \
             and goes more often than the flash limit allows, but the places that flash that often \
             themselves are too few to count. An object can flash while it jumps, or lights in \
             different places can flash in turn. The places overlap too little for seizurecheck to \
             judge which, so it doesn't change the verdict. A video without this warning can still hold \
             such a flash. Clause: {clause}."
        ),
        WarningKind::LargeInView => format!(
            "Large flash within the area limit, {start} to {end}: more flashes than the flash limit \
             allows, on an area that this rule set allows as a share of the frame.{} The text limits \
             the share alone, so it doesn't change the verdict. Clause: {clause}.",
            warning.solid_angle.map_or_default(large_in_view)
        ),
        WarningKind::RelaxedTier => format!(
            "Relaxed tier, {start} to {end}: the flashing in this time span stays within the \
             limits only under the tier of this rule set that allows more flashes for a short \
             time. Clause: {clause}."
        ),
        WarningKind::PatternsAddUp => format!(
            "Patterns that add up, {start} to {end}: no pattern is over the area limit, but \
             together they are. seizurecheck measures each pattern on its own, so it doesn't change \
             the verdict. Clause: {clause}."
        ),
        WarningKind::UncountedPattern => format!(
            "Uncounted pattern, {start} to {end}: stripes over 25% of the frame were not counted, \
             because they don't continue from one line to the next or cross like a \
             checkerboard.{} Clause: {clause}.",
            warning
                .uncounted
                .map_or_default(|uncounted| uncounted_shares(uncounted, &warning.area))
        ),
        WarningKind::FlowingPattern => format!(
            "Flowing pattern, {start} to {end}: a pattern over 25% of the frame flows smoothly \
             in one direction, which the text exempts. Clause: {clause}."
        ),
        WarningKind::ShortPattern => format!(
            "Short pattern, {start} to {end}: a pattern over 25% of the frame left before it had \
             been on screen for 0.5 s. The text gives no time, and seizurecheck counts a pattern \
             from 0.5 s on. Clause: {clause}."
        ),
    };
    let found = warning
        .found_in
        .map_or_default(|measurement| format!(" {}", found_in(measurement)));
    let measured = warning
        .measured_with
        .map_or_default(|model| format!(" {}", measured_with(model)));
    format!("{text} {over}{found}{measured}")
}

/// The display a failure or a warning was measured on, for a file measured on several.
pub(crate) fn measured_with(model: PhotometricModel) -> String {
    format!("Measured on {}.", photometric_model(model))
}

/// The photometric model of a rule set and, for a file measured on several displays, the others.
fn displays_in_words(rule_set: &RuleSetResult) -> String {
    let stated = photometric_model(rule_set.photometric_model);
    if rule_set.also_measured_with.is_empty() {
        return format!("Light measured with {stated}.");
    }
    let others: Vec<String> = rule_set
        .also_measured_with
        .iter()
        .map(|&model| photometric_model(model))
        .collect();
    format!(
        "Light measured with {stated}, the display the file states, and again with {}; the rule \
         set fails when either fails, and each failure names its display.",
        others.join(" and with ")
    )
}

/// Which of the two measurements of an interlaced file found a failure or a warning.
pub(crate) fn found_in(measurement: FoundIn) -> &'static str {
    match measurement {
        FoundIn::Frames => "Found in the frames as decoded, both fields woven into one picture.",
        FoundIn::Fields => "Found in the fields, each shown on its own.",
    }
}

fn red_transition(transition: crate::RedTransition) -> String {
    use crate::RedTransition;
    match transition {
        RedTransition::Measured { red_cd_m2, other_cd_m2 } => format!(
            "At the first failing frame the sampled change measured {} cd/m² at saturated red and {} cd/m² at the other colour.",
            format::decimal(red_cd_m2.value(), 6), format::decimal(other_cd_m2.value(), 6)
        ),
        RedTransition::NoCommonPair => "The sampled changes at the first failing frame give no single pair of colours to measure.".to_owned(),
        RedTransition::GradualOnly => "Only gradual red changes failed at the first frame of this span. The analysis keeps no endpoint luminances for those changes.".to_owned(),
        RedTransition::RangeStart => "This failure starts at the edge of the requested range. Its first transition may be outside the range, so no endpoint luminances are given.".to_owned(),
    }
}

fn failure_view(
    rule_set: &RuleSetResult,
    index: usize,
    failure: &Failure,
    report: &Report,
    stills_by_failure: &HashMap<(&str, usize), Vec<&EncodedStill<'_>>>,
    marks: &HashMap<(&str, usize), &Mark>,
) -> FailureView {
    let titles: Vec<String> = failure
        .interpretations
        .iter()
        .filter_map(|id| {
            rule_set
                .interpretations
                .iter()
                .find(|interpretation| &interpretation.id == id)
                .map(|interpretation| in_this_report(&interpretation.title))
        })
        .collect();
    let stills = stills_by_failure
        .get(&(rule_set.id.as_str(), index))
        .map_or_default(|list| {
            list.iter()
                .map(|encoded| still_view(encoded, failure))
                .collect()
        });
    let mark = marks
        .get(&(rule_set.id.as_str(), index))
        .map(|mark| MarkView {
            failure: failure.clone(),
            picture: mark.picture.clone(),
            still: OnceLock::new(),
        });
    FailureView {
        heading: format!(
            "{}, {} to {}{}",
            kind_label(failure.kind),
            format::moment(failure.start),
            format::moment(failure.end),
            spanned(failure.start, failure.end)
        ),
        fixing: failure_fixing(failure.kind),
        clause: format!("Clause: {}", failure.clause),
        found_in: failure.found_in.map(found_in),
        measured_with: failure.measured_with.map(measured_with),
        recommendation: failure.recommendation_in_words(),
        limit: limit(failure),
        measurements: failure
            .measurements
            .iter()
            .map(|measurement| measurement_against(measurement, Some(&failure.limit)))
            .collect(),
        area: labelled_area(failure),
        found: failure
            .pattern_found_in_words(&report.viewing_condition, &report.video)
            .into_iter()
            .chain(failure.red_transition.map(red_transition))
            .collect(),
        lenient: lenient_readings(failure, &rule_set.interpretations),
        relies_on: relies_on(failure, &titles),
        stills,
        mark,
    }
}

/// What the report says of the lenient readings of a failure: which interpretations it rests on
/// alone, or whether the lenient readings seizurecheck evaluates remove it only together, or that it
/// remains under all of them. A failure that remains names the interpretations whose lenient
/// reading seizurecheck does not evaluate, so that nobody reads it as a failure that rests on no
/// interpretation. Each sentence ends with the interpretations it is about, each by its applied
/// reading and then its identifier, which `interpretations`, the rule set's list, gives. Why:
/// `docs/adr/0166-report-sentences-name-an-interpretation-by-its-reading.md`.
pub(crate) fn lenient_readings(failure: &Failure, interpretations: &[Interpretation]) -> String {
    let in_words = |ids: &[String]| named(ids, interpretations);
    let evaluated = in_words(&failure.lenient_readings_evaluated);
    let found = match failure.rests_on.as_slice() {
        [] if failure.removed_under_lenient_readings => format!(
            "No interpretation alone removes this failure, but seizurecheck would not report it \
             under the lenient readings it evaluates for it read together: {evaluated}."
        ),
        [] if failure.lenient_readings_evaluated.is_empty() => {
            "seizurecheck evaluates no lenient reading for this kind of failure.".to_owned()
        }
        [] => format!(
            "This failure remains under every lenient reading seizurecheck evaluates for it: \
             {evaluated}."
        ),
        [_] => format!(
            "This failure rests on one interpretation alone, and under its lenient reading \
             seizurecheck would not report it: {}.",
            in_words(&failure.rests_on)
        ),
        _ => format!(
            "This failure rests on each of these interpretations alone, and under the lenient \
             reading of any one of them seizurecheck would not report it: {}.",
            in_words(&failure.rests_on)
        ),
    };
    if failure.removed_under_lenient_readings || failure.lenient_readings_not_evaluated.is_empty() {
        return found;
    }
    format!(
        "{found} seizurecheck does not evaluate the lenient readings of these interpretations, so the \
         failure can still rest on one of them: {}.",
        in_words(&failure.lenient_readings_not_evaluated)
    )
}

/// What the report says of the verdict under the lenient readings, for a rule set the video
/// fails.
pub(crate) fn verdict_under_lenient_readings(rule_set: &RuleSetResult) -> Option<&'static str> {
    (rule_set.verdict == Verdict::Fail).then_some(match rule_set.verdict_under_lenient_readings {
        Verdict::Pass => {
            "The video would pass under the lenient readings seizurecheck evaluates for this rule \
             set. The verdict is the one of the readings seizurecheck applies."
        }
        Verdict::Fail => {
            "The video would still fail under the lenient readings seizurecheck evaluates for this \
             rule set."
        }
    })
}

/// What the verdict line says of a fail whose every failure rests on an interpretation whose
/// applied reading is the stricter side of a point the text is silent on: those interpretations,
/// each by its applied reading and its identifier. `None` for a pass, when some failure rests
/// on none of them, and when flashes that move elsewhere are left out of the failures. Why:
/// `docs/adr/0453-the-verdict-names-the-stricter-side-every-failure-rests-on.md`.
pub(crate) fn stricter_sides(rule_set: &RuleSetResult) -> Option<String> {
    if rule_set.verdict != Verdict::Fail
        || rule_set.failures.is_empty()
        || rule_set.moving_flashes_elsewhere
    {
        return None;
    }
    let ids: Vec<String> = rule_set
        .interpretations
        .iter()
        .filter(|interpretation| interpretation.stricter_side)
        .filter(|interpretation| {
            rule_set
                .failures
                .iter()
                .all(|failure| failure.rests_on.contains(&interpretation.id))
        })
        .map(|interpretation| interpretation.id.clone())
        .collect();
    let sides = named(&ids, &rule_set.interpretations);
    match ids.len() {
        0 => None,
        1 => Some(format!(
            "every failure rests on the stricter side seizurecheck takes where the text is \
             silent: {sides}"
        )),
        _ => Some(format!(
            "every failure rests on each of these stricter sides seizurecheck takes where the \
             text is silent: {sides}"
        )),
    }
}

/// [`stricter_sides`] as a sentence of its own, for the HTML report.
fn stricter_sides_sentence(rule_set: &RuleSetResult) -> Option<String> {
    stricter_sides(rule_set).map(|words| {
        let mut letters = words.chars();
        letters.next().map_or_else(String::new, |first| {
            format!("{}{}.", first.to_uppercase(), letters.as_str())
        })
    })
}

/// The interpretations `ids`, each by its applied reading and then its identifier, joined by
/// semicolons because a reading can hold a comma. An identifier the list lacks stays bare; a
/// report refuses a failure that names one its rule set does not list.
fn named(ids: &[String], interpretations: &[Interpretation]) -> String {
    ids.iter()
        .map(|id| {
            interpretations
                .iter()
                .find(|interpretation| &interpretation.id == id)
                .map_or_else(
                    || id.clone(),
                    |interpretation| format!("{} ({id})", interpretation.applied_reading),
                )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// What the report says under a failure that names interpretations of its own: how many of its
/// transitions are balanced, where it has the numbers, and then what each interpretation says,
/// by its title.
fn relies_on(failure: &Failure, titles: &[String]) -> Option<String> {
    if titles.is_empty() {
        return None;
    }
    let balanced = balanced_transitions(failure).map(|words| format!("{words}."));
    let sentences: Vec<&str> = balanced
        .as_deref()
        .into_iter()
        .chain(titles.iter().map(String::as_str))
        .collect();
    Some(sentences.join(" "))
}

/// The words of an interpretation as the HTML report prints them. The words are written for
/// every report, and a sentence that sends the reader to "the HTML report", where the still frames
/// are, points inside the HTML report at the report itself.
fn in_this_report(title: &str) -> String {
    title.replace("the HTML report", "this report")
}

/// The share of a failure's transitions that are balanced, for a failure that names an
/// interpretation. The analysis decides from which share a failure names one. Below it the
/// share explains nothing to a reader, and the JSON report still holds the numbers.
pub(crate) fn balanced_transitions(failure: &Failure) -> Option<String> {
    if failure.interpretations.is_empty() {
        return None;
    }
    let balanced = failure.balanced_transitions?;
    Some(format!(
        "{}% of the transitions of this failure are balanced",
        format::percent_rounded_down(balanced.balanced, balanced.transitions)
    ))
}

/// Decimals of a stripe period in pixels, which comes in steps of 1/16 pixel.
const PERIOD_PLACES: usize = 4;

/// The area of a failure with the label that says what it counts.
pub(crate) fn labelled_area(failure: &Failure) -> String {
    format!("{}: {}", area_label(&failure.limit), failure_area(failure))
}

/// The period, the even stripes and the onset of a failing pattern, seen under
/// `viewing_condition`. A page that stretches the picture gives a lower and an upper bound
/// on cycles per degree across all stripe directions.
pub(crate) fn pattern_found(
    found: &PatternFound,
    pattern_area: &Area,
    viewing_condition: &ViewingCondition,
    stretched: bool,
) -> Vec<String> {
    let pixels = |period: StripePeriod| format::decimal(period.pixels.value(), PERIOD_PLACES);
    let (shortest, longest) = (found.shortest_period, found.longest_period);
    let range = |from: String, to: String| {
        if from == to {
            from
        } else {
            format!("{from} to {to}")
        }
    };
    // The shortest period has the most cycles per degree, so its number ends the range.
    let nearest = range(
        format::number(longest.cycles_per_degree),
        format::number(shortest.cycles_per_degree),
    );
    let coarse_end = longest
        .cycles_per_degree_at_coarse_end
        .zip(shortest.cycles_per_degree_at_coarse_end)
        .map(|(longest, shortest)| range(format::number(longest), format::number(shortest)));
    let frequency = match (coarse_end, viewing_condition) {
        (None, _) => format!("{nearest} cycles per degree"),
        (
            Some(coarse_end),
            ViewingCondition::Stated {
                screen_diagonal_mm: Some(_),
                farthest_viewing_distance_mm,
                ..
            },
        ) => {
            let (from_nearest, from_farthest) = if farthest_viewing_distance_mm.is_some() {
                (
                    " from the nearest viewing distance",
                    " from the farthest distance",
                )
            } else {
                ("", "")
            };
            format!(
                "{nearest} cycles per degree{from_nearest} on the picture of the video's shape, \
                 {coarse_end}{from_farthest} on a 16:9 screen turned the other way"
            )
        }
        (Some(coarse_end), _) => format!(
            "{nearest} cycles per degree from the nearest viewing distance, {coarse_end} from the \
             farthest"
        ),
    };
    let bounds = if stretched {
        ". The page stretches the picture, so these figures are bounds: the stripes have at least \
         the first ones and at most the second, whatever their direction"
    } else {
        ""
    };
    let periods = format!(
        "Stripe period: {} pixels, {frequency}{bounds}",
        range(pixels(shortest), pixels(longest))
    );
    let even = Number::ratio(
        u64::from(found.even_pixels) * 100,
        u64::from(pattern_area.pixels.max(1)),
    );
    vec![
        periods,
        format!(
            "Even stripes: {}% of the pattern area",
            format::against(even.value(), 0.0, format::PERCENT_PLACES).0
        ),
        format!(
            "On screen from {}; a pattern counts once it has been on screen for 0.5 s",
            format::time(found.onset)
        ),
    ]
}

fn still_view(encoded: &EncodedStill<'_>, failure: &Failure) -> StillView {
    let outline = encoded.outline.map(Rectangle::from);
    let outlined = if failure.focus.is_some() {
        "display focus"
    } else {
        match failure.kind {
            FailureKind::LuminanceFlash | FailureKind::RedFlash => "flash area",
            FailureKind::SceneChange => "scene change",
            FailureKind::StationaryPattern | FailureKind::ChangingPattern => "pattern",
        }
    };
    let frame = which_frame(encoded.time, failure);
    let mut caption = if outline.is_some() {
        format!(
            "{frame} at {}, {outlined} outlined",
            format::moment(encoded.time)
        )
    } else {
        format!("{frame} at {}", format::moment(encoded.time))
    };
    if let Some(source) = encoded.source {
        use std::fmt::Write as _;
        write!(
            &mut caption,
            "; source picture {}, {} field, presentation sample {}; indices start at 0",
            source.picture, source.field, source.sample
        )
        .expect("writing into a string succeeds");
    }
    StillView {
        data_uri: Picture::new(encoded.data_uri.clone()),
        width: encoded.width.get(),
        height: encoded.height.get(),
        outline,
        caption,
    }
}

/// Which frame of `failure` a still at `time` shows, in the words of its caption. A failure of
/// one frame has one still, called a frame like a still at any other time.
fn which_frame(time: Time, failure: &Failure) -> &'static str {
    let at = |moment: Time| time.cmp_exact(moment) == Ordering::Equal;
    match (at(failure.start), at(failure.end)) {
        (true, false) => "First frame",
        (false, true) => "Last frame",
        _ => "Frame",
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
            WarningKind::MovingFlash => "possible flash on a moving object warning",
            WarningKind::LargeInView => "large flash within the area limit warning",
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
            CountScope::WholeVideo => Some(
                "Counts cover the reported frames and require the rule set's area. \
                 Tier and pacing rules also affect the verdict.",
            ),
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
        let end = coordinate(x_of(stretch.until, drawn));
        points.extend([format!("{start},{height}"), format!("{end},{height}")]);
        previous_end = Some(stretch.until);
    }
    if let Some(end) = previous_end {
        points.push(format!("{},{base}", coordinate(x_of(end, drawn))));
    }
    points.push(format!("{},{base}", coordinate(DRAWING_WIDTH)));
    points.join(" ")
}

/// One line per value, labelled with every limit at that value. Two limits at one value share a
/// line, so neither hides the other.
fn limit_lines(limits: &[CountLimit]) -> Vec<(u32, String)> {
    let mut by_value: BTreeMap<u32, [Vec<String>; 2]> = BTreeMap::new();
    for limit in limits {
        let effect = match limit.effect {
            CountEffect::RelaxedTier => 0,
            CountEffect::Fails => 1,
        };
        by_value.entry(limit.limit).or_default()[effect]
            .push(kind_label(limit.kind).to_lowercase());
    }
    by_value
        .into_iter()
        .map(|(value, [tier, fails])| (value, limit_label(value, &tier, &fails)))
        .collect()
}

/// The label of a limit line. Where a count that fails and the start of a relaxed tier share a
/// value, the count that fails comes first, so that its "more than ... fails" is not read as said
/// of the tier, which allows more.
fn limit_label(value: u32, tier: &[String], fails: &[String]) -> String {
    let fails_words = |separator: &str| {
        format!(
            "Limit for {}: {value}{separator} {} fails",
            fails.join(" and "),
            format::failing(Comparison::MoreThan, &value.to_string())
        )
    };
    let tier_words = |start: &str| format!("{start} tier for {} above {value}", tier.join(" and "));
    match (tier.is_empty(), fails.is_empty()) {
        (false, false) => format!("{}; {}", fails_words(","), tier_words("relaxed")),
        (false, true) => tier_words("Relaxed"),
        (true, false) => fails_words(";"),
        (true, true) => String::new(),
    }
}

fn highest(stretches: &[CountStretch]) -> String {
    let highest = stretches
        .iter()
        .fold(None, |best: Option<&CountStretch>, stretch| match best {
            Some(best)
                if (best.count, best.lower_bound) >= (stretch.count, stretch.lower_bound) =>
            {
                Some(best)
            }
            _ => Some(stretch),
        });
    match highest {
        Some(stretch) => format!(
            "Highest count: {}{} {} in one second, from {} to {}.",
            if stretches.iter().any(|stretch| stretch.lower_bound) {
                "at least "
            } else {
                ""
            },
            stretch.count,
            counted(stretch.kind),
            format::time(stretch.start),
            format::time(stretch.until)
        ),
        None => "Nothing was counted.".to_owned(),
    }
}

/// The codec, container, stream, rate and scan of the video, for example "mpeg2video in mxf,
/// video stream 0; 25 frames per second, top field first".
/// How many frames a span from `start` to `end` holds, the last one included, as ", 50 frames",
/// when the video has a frame rate.
fn spanned(start: Time, end: Time) -> String {
    match (start.frame(), end.frame()) {
        (Some(first), Some(last)) => format!(
            ", {}",
            brief::frames(last.saturating_sub(first).saturating_add(1))
        ),
        _ => String::new(),
    }
}

fn video_format(video: &Video) -> String {
    let rate = video.frame_rate.map_or_else(
        || "no constant frame rate".to_owned(),
        |rate| {
            let per_second = format::decimal(rate.frames_per_second(), format::NUMBER_PLACES);
            if rate.denominator() == 1 {
                format!("{per_second} frames per second")
            } else {
                format!(
                    "{per_second} frames per second ({}/{})",
                    rate.numerator(),
                    rate.denominator()
                )
            }
        },
    );
    let timecode = video
        .timecode
        .as_ref()
        .map_or_default(|timecode| format!("; {}", brief::start_timecode(timecode)));
    format!(
        "{} in {}, video stream {}; {rate}, {}{timecode}",
        video.codec,
        video.container,
        video.stream,
        brief::scan(video.scan)
    )
}

/// The size of the frames, how many were measured and how long the file is, and for an animated
/// image where its loop ends.
fn measured(report: &Report) -> String {
    let video = &report.video;
    let size = format!("{} x {} pixels", video.width, video.height);
    let frames = brief::frames(video.frames);
    let looped = video
        .loop_duration
        .map(|end| format!(", analysed as a loop to {}", format::time(end)));
    match video.duration.map(format::time) {
        Some(length) if report.time_range.is_some() => format!(
            "{size}, {frames} measured in the time range and its margins; the file is {length} \
             long{}",
            looped.unwrap_or_default()
        ),
        Some(length) if let Some(looped) = looped => {
            format!("{size}, {length} long{looped}, {frames} measured")
        }
        Some(length) => format!("{size}, {frames}, {length} long"),
        None => format!(
            "{size}, {frames} measured in the time range and its margins; the length of the file \
             was not measured, because decoding stopped after the time range"
        ),
    }
}

fn about(report: &Report) -> Vec<Fact> {
    let colour = &report.video.colour;
    let source = match report.viewing_condition {
        ViewingCondition::Default { .. } => "default",
        ViewingCondition::Stated { .. } | ViewingCondition::ShownAt { .. } => "stated",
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
            value: measured(report),
        },
        Fact {
            label: "Format",
            value: video_format(&report.video),
        },
        Fact {
            label: "Colour",
            value: format!(
                "primaries {}, transfer {}, matrix {}, {} range",
                colour.primaries,
                colour.transfer,
                colour.matrix,
                colour.range.in_words()
            ),
        },
        Fact {
            label: "Viewing condition",
            value: viewing,
        },
        Fact {
            label: "Written by",
            value: format!("seizurecheck {}", report.tool_version),
        },
        Fact {
            label: "Report format",
            value: format!("JSON schema version {SCHEMA_VERSION}"),
        },
    ];
    if let Some(range) = report.time_range {
        facts.insert(
            5,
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

#[cfg(test)]
mod tests {
    use super::*;

    const FAILURE_KINDS: [FailureKind; 5] = [
        FailureKind::LuminanceFlash,
        FailureKind::RedFlash,
        FailureKind::SceneChange,
        FailureKind::StationaryPattern,
        FailureKind::ChangingPattern,
    ];

    const WARNING_KINDS: [WarningKind; 8] = [
        WarningKind::ExtendedFlashing,
        WarningKind::MovingFlash,
        WarningKind::LargeInView,
        WarningKind::RelaxedTier,
        WarningKind::PatternsAddUp,
        WarningKind::UncountedPattern,
        WarningKind::FlowingPattern,
        WarningKind::ShortPattern,
    ];

    /// The anchors GitHub gives the page's second-level headings, which are simple words.
    fn section_anchors(page: &str) -> Vec<String> {
        page.lines()
            .filter_map(|line| line.strip_prefix("## "))
            .map(|heading| heading.to_lowercase().replace(' ', "-"))
            .collect()
    }

    #[test]
    fn every_kind_links_to_a_section_of_the_fixing_page() {
        // The link is the kind's anchor in the fixing page, so it resolves when the page has a
        // heading with that anchor.
        let page = include_str!("../../../../docs/fixing-a-failure.md");
        let anchors = section_anchors(page);
        let check = |link: FixingLink, kind: &str| {
            let anchor = link.url.rsplit('#').next().expect("an anchor");
            assert!(
                anchors.iter().any(|found| found == anchor),
                "no section for {kind}: {anchor}"
            );
        };
        for kind in FAILURE_KINDS {
            check(failure_fixing(kind), &format!("{kind:?}"));
        }
        for kind in WARNING_KINDS {
            check(warning_fixing(kind), &format!("{kind:?}"));
        }
    }
}
