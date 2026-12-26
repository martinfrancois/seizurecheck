//! The brief words of the terminal summary: a failure or a warning in a clause or two, with each
//! measured value against its limit. The numbers are formatted as in the HTML report, so a value
//! never reads on the wrong side of its limit. The reports keep the clause, the window's place,
//! what the pattern check found and the other details. Why:
//! `docs/adr/0362-the-summary-is-one-aligned-line-per-rule-set-in-the-readers-order.md`.

use super::format;
use super::view::{kind_label, solid_angle};
use crate::model::{
    Area, Comparison, Curve, Failure, FailureKind, FoundIn, LargestFlashArea, Limit, Measurement,
    Number, PhotometricModel, Quantity, Region, Scan, StartTimecode, Time, TimeRange,
    TimecodeSource, Video, ViewingCondition, Warning, WarningKind,
};

/// The video, for example "25 frames over 0:01.00, 100×64, 25 fps, top field first, mpeg2video
/// in mxf": the frames measured and how long they last, the size, the rate, the scan, the codec
/// and the container. A run that stopped after a time range gives no length.
pub(crate) fn video(video: &Video, of_a_time_range: bool) -> String {
    let length = video.duration.map(format::time);
    let analysed = video.loop_duration.map(format::time);
    let measured = match (of_a_time_range, length) {
        (_, Some(length)) if analysed.is_some() => format!(
            "{length} long, analysed as a loop over {}, {} measured",
            analysed.unwrap_or_default(),
            frames(video.frames)
        ),
        (false, Some(length)) => format!("{} over {length}", frames(video.frames)),
        (true, Some(length)) => format!("{} measured, file {length} long", frames(video.frames)),
        (false, None) => frames(video.frames),
        (true, None) => format!("{} measured", frames(video.frames)),
    };
    let rate = video.frame_rate.map_or_else(
        || "no constant frame rate".to_owned(),
        |rate| {
            format!(
                "{} fps",
                format::decimal(rate.frames_per_second(), format::NUMBER_PLACES)
            )
        },
    );
    let timecode = video
        .timecode
        .as_ref()
        .map_or_default(|timecode| format!(", {}", start_timecode(timecode)));
    format!(
        "{measured}, {}×{}, {rate}, {}, {} in {}{timecode}",
        video.width,
        video.height,
        scan(video.scan),
        video.codec,
        video.container
    )
}

/// The timecode of the first frame and where the file states it, such as "timecode 10:00:00:00
/// in the container", and that the report counts no timecode from it when it can't.
pub(crate) fn start_timecode(timecode: &StartTimecode) -> String {
    let source = match timecode.source {
        TimecodeSource::Container => "the container",
        TimecodeSource::Stream => "the stream",
    };
    let counted = if timecode.frames_per_second.is_some() {
        ""
    } else {
        ", not counted: the frames keep no rate a timecode counts in"
    };
    format!("timecode {} in {source}{counted}", timecode.start)
}

/// The frames from `start` to `end`, the last one included, and their timecodes where the file
/// states a timecode, such as "timecode 10:00:01:00–10:00:02:24, frames 25–74 (50 frames)".
/// Without a frame rate, the passes of a looping animated image, as [`passes_of`] gives them.
pub(crate) fn frames_of(start: Time, end: Time) -> Option<String> {
    if let Some(passes) = passes_of(start, end) {
        return Some(passes);
    }
    let (first, last) = (start.frame()?, end.frame()?);
    let frames = format!(
        "frames {first}–{last} ({})",
        self::frames(last.saturating_sub(first).saturating_add(1))
    );
    Some(match (start.timecode(), end.timecode()) {
        (Some(from), Some(to)) => format!("timecode {from}–{to}, {frames}"),
        _ => frames,
    })
}

/// The frame at `at` and its timecode where the file states one, such as "timecode 10:00:01:00,
/// frame 25". Without a frame rate, its place in a pass after the first of a looping animated
/// image, such as "in the second pass, 0:00.10 of the file".
pub(crate) fn frame_of(at: Time) -> Option<String> {
    if let Some(later) = at.pass().filter(|pass| pass.number() > 1) {
        return Some(format!(
            "in the {}, {} of the file",
            pass(later.number()),
            format::time(later.in_the_file())
        ));
    }
    let frame = at.frame()?;
    Some(match at.timecode() {
        Some(timecode) => format!("timecode {timecode}, frame {frame}"),
        None => format!("frame {frame}"),
    })
}

/// Where a span that reaches past the first pass of a looping animated image lies in the file,
/// such as "in the second pass, 0:00.10 to 0:00.50 of the file". `None` for a span in the first
/// pass, whose times are the file's, and for a file that does not loop.
pub(crate) fn passes_of(start: Time, end: Time) -> Option<String> {
    let (first, last) = (start.pass()?, end.pass()?);
    let (from, to) = (
        format::time(first.in_the_file()),
        format::time(last.in_the_file()),
    );
    if last.number() == 1 {
        None
    } else if first.number() == last.number() {
        Some(format!(
            "in the {}, {from} to {to} of the file",
            pass(last.number())
        ))
    } else {
        Some(format!(
            "from {from} of the file in the {} to {to} in the {}",
            pass(first.number()),
            pass(last.number())
        ))
    }
}

/// The name of pass `number`, counted from 1, such as "second pass" or "27th pass".
pub(crate) fn pass(number: u64) -> String {
    const NAMES: [&str; 10] = [
        "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth",
        "tenth",
    ];
    let name = usize::try_from(number)
        .ok()
        .and_then(|number| NAMES.get(number.checked_sub(1)?));
    if let Some(name) = name {
        return format!("{name} pass");
    }
    let ending = match (number % 10, number % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{number}{ending} pass")
}

/// A count of frames, for example "1 frame" or "1,250 frames".
pub(crate) fn frames(count: u64) -> String {
    let noun = if count == 1 { "frame" } else { "frames" };
    format!("{} {noun}", format::grouped(count))
}

/// The scan of the frames, for example "top field first".
pub(crate) const fn scan(scan: Scan) -> &'static str {
    match scan {
        Scan::Progressive => "progressive",
        Scan::TopFieldFirst => "top field first",
        Scan::BottomFieldFirst => "bottom field first",
        Scan::Interlaced => "interlaced, field order not stated",
        Scan::Mixed => "progressive and interlaced, or both field orders, mixed",
    }
}

/// A failure, for example "luminance flashes: 7+ transitions a second (max 6), 56.2% of the
/// frame (max 25%)". A failure of a relaxed tier says so after its kind, since the limits it
/// gives are the tier's, one of an interlaced file measured both ways names the measurement
/// that found it, for example "luminance flashes in the fields: ...", and one of a file measured
/// on several displays names its display, for example "luminance flashes on a display with a
/// gamma of 2.2: ...".
pub(crate) fn failure(failure: &Failure) -> String {
    let tier = match failure.limit {
        Limit::RelaxedFlashes | Limit::RelaxedStrength { .. } | Limit::RelaxedDuration { .. } => {
            " (relaxed tier)"
        }
        Limit::MovingFlashes => " (moving)",
        Limit::FlashLimit | Limit::SceneChanges | Limit::PatternArea => "",
    };
    let parts: Vec<String> = failure
        .measurements
        .iter()
        .map(|measurement| against_limit(measurement, &failure.limit))
        .chain([failure_area(failure)])
        .collect();
    format!(
        "{}{tier}{}{}: {}",
        lower_first(kind_label(failure.kind)),
        found_in(failure.found_in),
        failure.measured_with.map_or_default(on_display),
        parts.join(", ")
    )
}

/// The display a failure or a warning was measured on, as it follows the kind in the summary.
fn on_display(model: PhotometricModel) -> String {
    let display = match model.curve {
        Curve::Srgb => "the sRGB curve",
        Curve::Bt1886 => "a BT.1886 display",
        Curve::OfcomTable => "Ofcom's voltage table",
        Curve::Gamma22 => "a display with a gamma of 2.2",
        Curve::Gamma28 => "a display with a gamma of 2.8",
        Curve::PngGamma => {
            return format!(
                " on a display with {}",
                format::png_power(model.stated_gamma)
            );
        }
        Curve::Pq => "the PQ curve",
        Curve::Hlg => "an HLG display",
    };
    format!(" on {display}")
}

/// The measurement that found a failure or a warning, as it follows the kind in the summary, or
/// nothing for a file measured one way.
const fn found_in(found_in: Option<FoundIn>) -> &'static str {
    match found_in {
        Some(FoundIn::Frames) => " in the frames",
        Some(FoundIn::Fields) => " in the fields",
        None => "",
    }
}

/// A warning, which changes no verdict, so its area is set against its area limit without
/// saying what fails, for example "warning: flashing near the limits for a long stretch, on 100%
/// of the frame (limit 25%); changes no verdict".
pub(crate) fn warning(warning: &Warning) -> String {
    let area = area_against(&warning.area, |limit| format!("limit {limit}"));
    let words = match warning.kind {
        WarningKind::ExtendedFlashing => format!(
            "warning: flashing near the limits for a long stretch, on {area}; changes no verdict"
        ),
        WarningKind::MovingFlash => format!(
            "warning: possible flash on a moving object, on {area}; seizurecheck can't judge it, so \
             it changes no verdict"
        ),
        WarningKind::LargeInView => format!(
            "warning: large flash within the area limit, on {area}{}; changes no verdict",
            warning.solid_angle.map_or_default(|angle| {
                let (steradians, limit) = solid_angle(angle);
                format!(", {steradians} sr of the view (over {limit})")
            })
        ),
        WarningKind::RelaxedTier => {
            format!("warning: flashing within the limits only under the relaxed tier, on {area}")
        }
        WarningKind::PatternsAddUp => {
            format!("warning: patterns that add up to {area}; each alone is within the limit")
        }
        WarningKind::UncountedPattern => format!(
            "warning: stripes on {area} not counted, as they don't continue from line to line or \
             cross like a checkerboard"
        ),
        WarningKind::FlowingPattern => format!(
            "warning: a pattern on {area} flows smoothly in one direction, which the text exempts"
        ),
        WarningKind::ShortPattern => format!(
            "warning: a pattern on {area} left before 0.5 s; the text gives no time, and \
             seizurecheck counts a pattern from 0.5 s on"
        ),
    };
    let display = warning.measured_with.map_or_default(on_display);
    match warning.found_in {
        Some(FoundIn::Frames) => format!("{words}; found in the frames{display}"),
        Some(FoundIn::Fields) => format!("{words}; found in the fields{display}"),
        None if display.is_empty() => words,
        None => format!("{words}; measured{display}"),
    }
}

/// The largest flash area of one kind that stayed within the area limit, for example "largest
/// luminance flash area: 24% of the frame (limit 25%)".
pub(crate) fn largest_flash_area(largest: &LargestFlashArea) -> String {
    format!(
        "largest {} area: {}",
        match largest.kind {
            FailureKind::RedFlash => "red flash",
            FailureKind::LuminanceFlash
            | FailureKind::SceneChange
            | FailureKind::StationaryPattern
            | FailureKind::ChangingPattern => "luminance flash",
        },
        area_against(&largest.area, |limit| format!("limit {limit}"))
    )
}

/// The viewing condition, for example "assumed 1920×1080 full screen, patterns seen from 3–9
/// screen heights away", with the distances only when `patterns` is true, or "23in diagonal
/// (509.2×286.4 mm), seen from 71cm (710 mm), as you stated". The default measures flashes in
/// a window of a 1920 x 1080 display and patterns over a band of distances; a stated one takes
/// one screen and one distance for both, see ADRs 0021, 0070, 0339 and 0369.
pub(crate) fn viewing(condition: &ViewingCondition, patterns: bool) -> String {
    match condition {
        ViewingCondition::Default {
            display_width_css_px,
            display_height_css_px,
            pattern_nearest_viewing_distance_picture_heights,
            pattern_farthest_viewing_distance_picture_heights,
        } => {
            let screen =
                format!("assumed {display_width_css_px}×{display_height_css_px} full screen");
            if patterns {
                format!(
                    "{screen}, patterns seen from {}–{} screen heights away",
                    format::number(*pattern_nearest_viewing_distance_picture_heights),
                    format::number(*pattern_farthest_viewing_distance_picture_heights)
                )
            } else {
                screen
            }
        }
        ViewingCondition::Stated { .. } => format!("{}, as you stated", stated(condition)),
        ViewingCondition::ShownAt {
            pattern_nearest_viewing_distance_css_px,
            pattern_farthest_viewing_distance_css_px,
            ..
        } => {
            let shown = format!("{}, as you stated", shown_at(condition));
            if patterns {
                format!(
                    "{shown}, patterns seen from {}–{} CSS pixels away",
                    format::grouped(u64::from(*pattern_nearest_viewing_distance_css_px)),
                    format::grouped(u64::from(*pattern_farthest_viewing_distance_css_px))
                )
            } else {
                shown
            }
        }
    }
}

/// The size a page shows the video at, such as "shown at 300×200 CSS pixels". Empty for any
/// other viewing condition.
pub(crate) fn shown_at(condition: &ViewingCondition) -> String {
    let ViewingCondition::ShownAt {
        shown_width_css_px,
        shown_height_css_px,
        ..
    } = condition
    else {
        return String::new();
    };
    format!("shown at {shown_width_css_px}×{shown_height_css_px} CSS pixels")
}

/// A stated screen and distance as the user gave them, each followed by what it is in
/// millimetres where the user gave another unit or a diagonal: "23in diagonal (509.2×286.4 mm),
/// seen from 71cm (710 mm)", or "509x286mm, seen from 711mm". Empty for the default.
pub(crate) fn stated(condition: &ViewingCondition) -> String {
    let ViewingCondition::Stated {
        screen,
        screen_diagonal_mm,
        screen_width_mm,
        screen_height_mm,
        distance,
        viewing_distance_mm,
        farthest_viewing_distance_mm,
    } = condition
    else {
        return String::new();
    };
    let millimetres = |value: Number| format::decimal(value.value(), 1);
    // The mapping writes each value as numbers followed by the unit's symbol, and no other unit
    // ends in "mm". A width in another unit than the height comes before the `x`.
    let in_millimetres = |given: &str| {
        given.strip_suffix("mm").is_some_and(|numbers| {
            numbers
                .chars()
                .all(|character| character.is_ascii_digit() || matches!(character, '.' | 'x'))
        })
    };
    let picture = format!(
        "{}×{} mm",
        millimetres(*screen_width_mm),
        millimetres(*screen_height_mm)
    );
    let screen = match screen_diagonal_mm {
        Some(_) => format!("{screen} diagonal ({picture})"),
        None if in_millimetres(screen) => screen.clone(),
        None => format!("{screen} ({picture})"),
    };
    // The mapping joins the two ends of a range with `..`.
    if distance.split("..").all(in_millimetres) {
        return format!("{screen}, seen from {distance}");
    }
    let farthest = farthest_viewing_distance_mm
        .map_or_default(|farthest| format!("–{}", millimetres(farthest)));
    format!(
        "{screen}, seen from {distance} ({}{farthest} mm)",
        millimetres(*viewing_distance_mm)
    )
}

/// The time range, what the analysis read before it, and that the verdicts cover it only. Why
/// the analysis reads before the range:
/// `docs/adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md`.
pub(crate) fn time_range(range: &TimeRange) -> String {
    format!(
        "{}–{} only{}, read from {}; the verdicts say nothing about the rest of the file, and a \
         check of the whole file can differ in this range",
        format::time(range.from),
        format::time(range.to),
        range.end_in_words(),
        format::time(range.from.saturating_sub(range.margin_before))
    )
}

/// A measurement against its limit, such as "7+ transitions a second (max 6)". Under the strength
/// or the duration limit of a relaxed tier the count is the one above which the tier applies,
/// which no count limit of its own caps, so it reads "(more than 6)", and the duration says when
/// the flashing began, since the failure starts only once it has lasted too long.
fn against_limit(measurement: &Measurement, broken: &Limit) -> String {
    let (measured, limit) = format::against(
        measurement.measured.value(),
        measurement.limit.value(),
        format::NUMBER_PLACES,
    );
    let measured = if measurement.lower_bound {
        format!("{measured}+")
    } else {
        measured
    };
    let allowed = |limit: &str| allowed(measurement.comparison, limit);
    match measurement.quantity {
        Quantity::TransitionsInOneSecond => match broken {
            Limit::RelaxedStrength { .. } | Limit::RelaxedDuration { .. } => format!(
                "{measured} transitions a second ({})",
                format::failing(measurement.comparison, &limit)
            ),
            Limit::FlashLimit
            | Limit::RelaxedFlashes
            | Limit::SceneChanges
            | Limit::MovingFlashes
            | Limit::PatternArea => {
                format!("{measured} transitions a second ({})", allowed(&limit))
            }
        },
        Quantity::SceneChangesInOneSecond => {
            format!("{measured} scene changes a second ({})", allowed(&limit))
        }
        Quantity::DurationSeconds => {
            let since = match broken {
                Limit::RelaxedDuration {
                    first_transition, ..
                } => {
                    format!(" from {}", format::time(*first_transition))
                }
                Limit::FlashLimit
                | Limit::RelaxedFlashes
                | Limit::RelaxedStrength { .. }
                | Limit::SceneChanges
                | Limit::MovingFlashes
                | Limit::PatternArea => String::new(),
            };
            format!(
                "lasted {measured} s{since} ({})",
                allowed(&format!("{limit} s"))
            )
        }
        Quantity::StripePairs => {
            format!("{measured} light-dark stripe pairs ({})", allowed(&limit))
        }
    }
}

/// What a limit allows: "max 6" where more than 6 fails, "below 25%" where 25% or more fails.
fn allowed(comparison: Comparison, limit: &str) -> String {
    match comparison {
        Comparison::MoreThan => format!("max {limit}"),
        Comparison::AtLeast => format!("below {limit}"),
    }
}

/// The area of a failure, with what the limit it broke counts.
fn failure_area(failure: &Failure) -> String {
    let area = &failure.area;
    match &failure.limit {
        Limit::SceneChanges => format!(
            "largest scene change {}",
            area_against(area, |limit| format!("{limit} or more makes one"))
        ),
        Limit::RelaxedStrength {
            change_cd_m2,
            comparison,
            darker_state_share,
        } => {
            let darker = darker_state_share.map_or_default(|share| {
                format!(
                    " (from a darker state of {} cd/m2 on, {} of it)",
                    share.from_cd_m2,
                    format::failing(
                        *comparison,
                        &format!("{}/{}", share.numerator, share.denominator)
                    )
                )
            });
            format!(
                "runs of {}{darker} on {}",
                format::failing(*comparison, &format!("{change_cd_m2} cd/m2")),
                failing_area(area)
            )
        }
        Limit::FlashLimit
        | Limit::RelaxedFlashes
        | Limit::RelaxedDuration { .. }
        | Limit::MovingFlashes
        | Limit::PatternArea => failing_area(area),
    }
}

/// An area against the limit it broke. A limit of 0 that any pixel breaks, as in the Trace
/// Center 2024 proposal, reads "any pixel over the count fails", not "max 0%": that proposal
/// tests the area of each transition before it counts it.
fn failing_area(area: &Area) -> String {
    area_against(area, |limit| {
        if area.limit == Number::from(0) {
            "any pixel over the count fails".to_owned()
        } else {
            allowed(area.comparison, limit)
        }
    })
}

/// The area's share and region, with `limit_words` given the limit in percent in parentheses,
/// such as "100% of a 22×17 px window (max 25%)".
fn area_against(area: &Area, limit_words: impl Fn(&str) -> String) -> String {
    let (share, limit) = format::against(
        area.share.value() * 100.0,
        area.limit.value() * 100.0,
        format::PERCENT_PLACES,
    );
    let limit = limit_words(&format!("{limit}%"));
    match area.region {
        Region::WholeFrame => format!("{share}% of the frame ({limit})"),
        Region::Window(window) if window.pixels() < area.region_pixels => format!(
            "{share}% of the {} pixels in the full window ({limit})",
            format::grouped(area.region_pixels)
        ),
        Region::Window(window) => format!(
            "{share}% of {} {}×{} px window ({limit})",
            format::indefinite_article(window.width.get()),
            window.width,
            window.height
        ),
    }
}

/// `text` with its first letter in lower case, for a label that starts a sentence in the HTML
/// report and follows a symbol in the summary.
fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_lowercase().chain(chars).collect()
    })
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU64;

    use super::{frame_of, frames_of, pass};
    use crate::model::Time;

    /// A time of `hundredths` of a second in a loop whose passes last 0.9 s.
    fn at(hundredths: u64) -> Time {
        let time = |hundredths| Time::new(hundredths, NonZeroU64::new(100).expect("not 0"));
        time(hundredths).in_a_loop_of(time(90))
    }

    #[test]
    fn a_span_past_the_first_pass_names_its_pass_and_its_place_in_the_file() {
        assert_eq!(frames_of(at(10), at(50)), None);
        assert_eq!(
            frames_of(at(100), at(140)).as_deref(),
            Some("in the second pass, 0:00.10 to 0:00.50 of the file")
        );
        assert_eq!(
            frames_of(at(80), at(190)).as_deref(),
            Some("from 0:00.80 of the file in the first pass to 0:00.10 in the third pass")
        );
    }

    #[test]
    fn a_time_names_its_frame_or_its_place_in_a_later_pass() {
        assert_eq!(frame_of(at(10)), None);
        assert_eq!(
            frame_of(at(100)).as_deref(),
            Some("in the second pass, 0:00.10 of the file")
        );
        let time = Time::new(1, NonZeroU64::new(2).expect("not 0"));
        assert_eq!(
            frame_of(time.at_frame(12, None)).as_deref(),
            Some("frame 12")
        );
    }

    #[test]
    fn passes_have_ordinal_names() {
        for (number, name) in [
            (1, "first pass"),
            (10, "tenth pass"),
            (11, "11th pass"),
            (21, "21st pass"),
            (22, "22nd pass"),
            (23, "23rd pass"),
            (112, "112th pass"),
            (1_000, "1000th pass"),
        ] {
            assert_eq!(pass(number), name);
        }
    }
}
