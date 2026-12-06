//! The plain-text summary on standard output: one line per rule set with its verdict, its
//! photometric model, whether it would pass under the lenient readings seizurecheck evaluates, and
//! each failure with the interpretations it rests on and each warning under it, then what the
//! verdicts rest on. Measurements, areas, times, kinds, models and the viewing condition are in the words of
//! the HTML report, so both say the same thing. A verdict is the word "pass" or "fail", so the
//! summary reads the same without colour.

use std::fmt::Write as _;

use anstyle::{AnsiColor, Style};
use seizurecheck_report::{TimeRange, Verdict, ViewingCondition};

use crate::mapping::Entry;

/// What a failure's line adds to the share of its balanced transitions. The words of the
/// interpretation come far below the line, so the line says itself what the share can mean and
/// that it changes nothing. A reader who stops at the line must take neither a false alarm for a
/// flash nor a flash for a false alarm, see
/// `docs/adr/0289-the-motion-note-says-that-a-failure-from-motion-alone-may-be-a-false-alarm.md`.
const WHAT_THE_SHARE_CAN_MEAN: &str = "so the failure may be a false alarm if motion alone made \
                                       them and is real if an area flashes, and seizurecheck counts \
                                       them as flashing whatever makes them";

/// What the summary says besides the entries.
#[derive(Debug)]
pub struct Context<'a> {
    /// The viewing condition the verdicts assume.
    pub viewing_condition: &'a ViewingCondition,
    /// Things about the file a reader must know, such as other video streams.
    pub notices: Vec<String>,
    /// What seizurecheck does not check yet.
    pub not_checked: &'a [String],
    /// The part of the file the verdicts cover, or `None` for the whole file.
    pub time_range: Option<TimeRange>,
}

/// The summary, with the verdicts in colour when `colour` is true.
pub fn text(entries: &[Entry], context: &Context<'_>, colour: bool) -> String {
    let mut text = String::new();
    // A verdict for a time range says nothing about the rest of the file, so this comes first.
    if let Some(range) = context.time_range {
        let _ = writeln!(text, "{}\n", range.in_words());
    }
    for entry in entries {
        let result = &entry.result;
        let _ = writeln!(
            text,
            "{} ({}), analysis version {}: {}{}",
            result.name,
            entry.edition,
            result.analysis_version,
            verdict(result.verdict, colour),
            if result.provisional {
                ", provisional"
            } else {
                ""
            }
        );
        let _ = writeln!(
            text,
            "  Light measured with {}.",
            result.photometric_model.in_words()
        );
        if let Some(lenient) = result.verdict_under_lenient_readings_in_words() {
            let _ = writeln!(text, "  {lenient}");
        }
        for failure in &result.failures {
            let measurements: Vec<String> = failure
                .limit_in_words()
                .into_iter()
                .chain(
                    failure
                        .measurements
                        .iter()
                        .map(seizurecheck_report::Measurement::in_words),
                )
                .chain([failure.area_in_words()])
                .chain(failure.pattern_found_in_words())
                .chain(
                    failure
                        .balanced_transitions_in_words()
                        .map(|share| format!("{share}, {WHAT_THE_SHARE_CAN_MEAN}")),
                )
                .collect();
            let _ = writeln!(
                text,
                "  {}, {} to {}, {}: {}{}",
                failure.kind.in_words(),
                failure.start.in_words(),
                failure.end.in_words(),
                failure.clause,
                measurements.join("; "),
                failure
                    .recommendation_in_words()
                    .map_or_else(String::new, |words| format!(". {words}")),
            );
            let _ = writeln!(
                text,
                "    {}",
                failure.lenient_readings_in_words(&result.interpretations)
            );
        }
        for warning in &result.warnings {
            let _ = writeln!(text, "  Warning: {}", warning.in_words());
        }
    }
    viewing(&mut text, entries, context.viewing_condition);
    for notice in &context.notices {
        let _ = writeln!(text, "\n{notice}");
    }
    interpretations(&mut text, entries);
    evidence(&mut text, entries);
    let page = seizurecheck_report::what_a_pass_does_not_cover_url();
    if context.not_checked.is_empty() {
        let _ = writeln!(
            text,
            "\nThe page at {page} lists every known case a pass does not cover."
        );
    } else {
        let _ = writeln!(
            text,
            "\nseizurecheck does not check {} yet, so a pass says nothing about them. These are not \
             the only cases a pass does not cover. The page at {page} lists every known one.",
            context.not_checked.join(" or ")
        );
    }
    text
}

fn verdict(verdict: Verdict, colour: bool) -> String {
    let (word, style) = match verdict {
        Verdict::Pass => ("pass", Style::new().fg_color(Some(AnsiColor::Green.into()))),
        Verdict::Fail => (
            "fail",
            Style::new().fg_color(Some(AnsiColor::Red.into())).bold(),
        ),
    };
    if colour {
        format!("{style}{word}{style:#}")
    } else {
        word.to_owned()
    }
}

/// The viewing condition, when one was stated or a rule set relied on the default.
fn viewing(text: &mut String, entries: &[Entry], condition: &ViewingCondition) {
    match condition {
        ViewingCondition::Stated { .. } => {
            let _ = writeln!(
                text,
                "\nViewing condition: {}, as you stated.",
                condition.in_words()
            );
        }
        ViewingCondition::Default { .. } => {
            // A rule set with a window measured its area limit in a part of the field of view,
            // and a pattern rule turns stripes into cycles per degree, so both depend on the
            // screen and the distance.
            let relied: Vec<&str> = entries
                .iter()
                .filter(|entry| entry.result.window.is_some() || entry.result.pattern_rule)
                .map(|entry| entry.result.name.as_str())
                .collect();
            if relied.is_empty() {
                return;
            }
            let _ = writeln!(
                text,
                "\nViewing condition: none stated, so the verdicts of {} assume {}.",
                relied.join("; "),
                condition.in_words()
            );
            let _ = writeln!(
                text,
                "To state your screen and how far you sit from it, add --screen-mm \
                 <width>x<height> and --viewing-distance-mm <distance>, in millimetres."
            );
        }
    }
}

/// Each interpretation once, in the order the entries list them, with its identifier, which the
/// lines under the failures name it by.
fn interpretations(text: &mut String, entries: &[Entry]) {
    let listed = entries
        .iter()
        .flat_map(|entry| &entry.result.interpretations)
        .map(|interpretation| {
            (
                interpretation.id.as_str(),
                interpretation.title.as_str(),
                format!("{}, {}", interpretation.id, interpretation.record),
            )
        });
    once_each(text, "The verdicts rely on these interpretations:", listed);
}

/// The evidence notes of the failing rule sets, each once.
fn evidence(text: &mut String, entries: &[Entry]) {
    let listed = entries
        .iter()
        .filter(|entry| entry.result.verdict == Verdict::Fail)
        .flat_map(|entry| &entry.result.evidence_notes)
        .map(|note| (note.id.as_str(), note.summary.as_str(), note.record.clone()));
    // The notes come with every rule set that fails, whichever of its limits failed.
    once_each(
        text,
        "Evidence behind the limits of the rule sets that fail:",
        listed,
    );
}

/// Prints `heading` and then each `(id, sentence, source)` the first time its id comes, with the
/// source in parentheses, or nothing when there are none.
fn once_each<'a>(
    text: &mut String,
    heading: &str,
    listed: impl Iterator<Item = (&'a str, &'a str, String)>,
) {
    let mut seen: Vec<&str> = Vec::new();
    for (id, sentence, source) in listed {
        if seen.contains(&id) {
            continue;
        }
        if seen.is_empty() {
            let _ = writeln!(text, "\n{heading}");
        }
        seen.push(id);
        let _ = writeln!(text, "  {sentence} ({source})");
    }
}
