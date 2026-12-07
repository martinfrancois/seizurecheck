//! The plain-text summary on standard output. It gives the answer first: how many rule sets pass
//! and fail and the exit code. Then one line per rule set with its verdict and its count of
//! failures, and under it the first failure in time, with when, which clause and its
//! measurements against their limits, how many more the reports hold, and each warning.
//! Then what the reader needs to judge the verdicts: how transitions make flashes, the viewing
//! condition assumed or stated, what seizurecheck does not check, and where the full report is.
//! The list of interpretations, what their lenient readings do and the evidence notes are in the
//! HTML and JSON reports only, and so are the photometric model and the fixed values a user can't
//! set, so the summary fits a screen. Why:
//! `docs/adr/0355-the-summary-gives-the-answer-first-and-leaves-the-details-to-the-reports.md`.
//!
//! Measurements, areas, times, kinds, models and the viewing condition are in the words of the
//! HTML report, so both say the same thing. A verdict is the word "pass" or "fail", so the
//! summary reads the same without colour.

use std::fmt::Write as _;

use anstyle::{AnsiColor, Style};
use seizurecheck_report::{TimeRange, Verdict, ViewingCondition};

use crate::mapping::Entry;
use crate::terminal;

/// What a failure's lines add to the share of its balanced transitions. The words of the
/// interpretation are in the reports only, so the lines say themselves what the share can mean
/// and that it changes nothing. A reader who stops at the first line must take neither a false
/// alarm for a flash nor a flash for a false alarm, see
/// `docs/adr/0289-the-motion-note-says-that-a-failure-from-motion-alone-may-be-a-false-alarm.md`.
const MAY_BE_A_FALSE_ALARM: &str = "so it may be a false alarm if motion alone made them.";
const IS_REAL_IF_AN_AREA_FLASHES: &str = "It is real if an area flashes. Either way they count as \
                                          flashing; the report's stills show which.";

/// How many failures of a rule set the summary shows, the earliest first. A film can fail
/// hundreds of times; the reports hold every failure, and the verdict line counts them.
const SHOWN_FAILURES: usize = 1;

/// Where the failures the summary leaves out are, when an HTML report was written.
const SEE_THE_REPORT: &str = "see the report.";

/// Where the failures the summary leaves out are, when no HTML report was written.
const RUN_WITH_JSON: &str = "run again with --json - to list every failure.";

/// Where the HTML report went.
#[derive(Debug)]
pub enum FullReport {
    /// To this path, as the summary prints it.
    At(String),
    /// Nowhere, for this reason.
    NotWritten(String),
    /// Nowhere, as `--no-html` asked.
    Off,
}

/// What the summary says besides the entries.
#[derive(Debug)]
pub struct Context<'a> {
    /// The exit code of the run.
    pub exit_code: u8,
    /// The viewing condition the verdicts assume.
    pub viewing_condition: &'a ViewingCondition,
    /// Things about the file a reader must know, such as other video streams.
    pub notices: Vec<String>,
    /// What seizurecheck does not check yet.
    pub not_checked: &'a [String],
    /// The part of the file the verdicts cover, or `None` for the whole file.
    pub time_range: Option<TimeRange>,
    /// Where the HTML report went.
    pub full_report: FullReport,
}

/// The summary, with the verdicts in colour when `colour` is true.
pub fn text(entries: &[Entry], context: &Context<'_>, colour: bool) -> String {
    let mut text = String::new();
    let _ = writeln!(
        text,
        "{} Exit code {}.",
        seizurecheck_report::verdict_counts_in_words(entries.iter().map(|entry| &entry.result)),
        context.exit_code
    );
    // A verdict for a time range says nothing about the rest of the file, so this comes next.
    if let Some(range) = context.time_range {
        for sentence in range.in_sentences() {
            let _ = writeln!(text, "{sentence}");
        }
    }
    text.push('\n');
    for entry in entries {
        let result = &entry.result;
        let _ = writeln!(
            text,
            "{} ({}), analysis version {}: {}{}{}",
            result.name,
            entry.edition,
            result.analysis_version,
            verdict(result.verdict, colour),
            if result.provisional {
                ", provisional"
            } else {
                ""
            },
            match result.failures.len() {
                0 => String::new(),
                1 => " (1 failure)".to_owned(),
                count => format!(" ({count} failures)"),
            }
        );
        shown_failures(&mut text, result, &context.full_report);
        for warning in &result.warnings {
            let words = warning.in_words();
            for (index, sentence) in sentences(&words).enumerate() {
                let _ = writeln!(
                    text,
                    "{}{sentence}",
                    if index == 0 { "  Warning: " } else { "    " }
                );
            }
        }
    }
    let _ = writeln!(text, "\n{}", seizurecheck_report::TRANSITIONS_MAKE_FLASHES);
    viewing(&mut text, entries, context.viewing_condition);
    for notice in &context.notices {
        text.push('\n');
        for sentence in sentences(notice) {
            let _ = writeln!(text, "{sentence}");
        }
    }
    text.push('\n');
    interpretations(&mut text, entries);
    if !context.not_checked.is_empty() {
        let _ = writeln!(
            text,
            "seizurecheck does not check {} yet, so a pass says nothing about them.",
            context.not_checked.join(" or ")
        );
    }
    let _ = writeln!(
        text,
        "\nLimits of a pass: {}",
        seizurecheck_report::what_a_pass_does_not_cover_url()
    );
    let _ = writeln!(
        text,
        "How to read this: {}",
        seizurecheck_report::reading_the_output_url()
    );
    let _ = writeln!(
        text,
        "Full report:      {}",
        match &context.full_report {
            // A path can hold control characters, which a terminal would act on.
            FullReport::At(path) => terminal::line(path).into_owned(),
            FullReport::NotWritten(reason) => format!(
                "not written, because no directory took it ({}). Give one with --html PATH.",
                terminal::line(reason)
            ),
            FullReport::Off => "not written, as --no-html asked.".to_owned(),
        }
    );
    text
}

/// The first failures of `result` in time, and how many more there are and where to find them.
fn shown_failures(
    text: &mut String,
    result: &seizurecheck_report::RuleSetResult,
    full_report: &FullReport,
) {
    for failure in result
        .failures_in_time_order()
        .into_iter()
        .take(SHOWN_FAILURES)
    {
        failure_lines(text, failure);
    }
    let rest = match full_report {
        FullReport::At(_) => SEE_THE_REPORT,
        FullReport::NotWritten(_) | FullReport::Off => RUN_WITH_JSON,
    };
    match result.failures.len().saturating_sub(SHOWN_FAILURES) {
        0 => {}
        1 => {
            let _ = writeln!(text, "  and 1 more failure: {rest}");
        }
        more => {
            let _ = writeln!(text, "  and {more} more failures: {rest}");
        }
    }
}

/// A failure: its kind, time span and clause on one line, and each measurement in the words of
/// the HTML report on a line of its own under it, so each line fits a terminal 110 columns wide
/// where the words allow.
fn failure_lines(text: &mut String, failure: &seizurecheck_report::Failure) {
    let _ = writeln!(
        text,
        "  {}, {} to {}, {}:",
        failure.kind.in_words(),
        failure.start.in_words(),
        failure.end.in_words(),
        failure.clause,
    );
    let measured = failure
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
        .chain(failure.recommendation_in_words().map(str::to_owned));
    for line in measured {
        let _ = writeln!(text, "    {line}");
    }
    if let Some(share) = failure.balanced_transitions_in_words() {
        let _ = writeln!(text, "    {share}, {MAY_BE_A_FALSE_ALARM}");
        let _ = writeln!(text, "    {IS_REAL_IF_AN_AREA_FLASHES}");
    }
}

/// The sentences of `paragraph`, each ending where a full stop is followed by a space, so that
/// each takes a line of its own. A full stop inside a time, such as 0:00.07, is followed by a
/// digit and ends no sentence. The words come from the reports, which write no abbreviation.
fn sentences(paragraph: &str) -> impl Iterator<Item = &str> {
    let mut rest = paragraph;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let (sentence, next) = match rest.find(". ") {
            Some(index) => (&rest[..=index], &rest[index + 2..]),
            None => (rest, ""),
        };
        rest = next;
        Some(sentence)
    })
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

/// The viewing condition, the one assumption a user can change that can change a verdict: what
/// was stated, or, when a rule set relied on the default, what was assumed and how to state
/// another. The fixed values a user can't set, such as white at 200 cd/m2, are in the reports
/// only.
fn viewing(text: &mut String, entries: &[Entry], condition: &ViewingCondition) {
    let patterns = entries.iter().any(|entry| entry.result.pattern_rule);
    let Some(assumption) = condition.assumption_in_words(patterns) else {
        let _ = writeln!(
            text,
            "Viewing condition: {}, as you stated.",
            condition.in_words()
        );
        return;
    };
    // A rule set with a window measured its area limit in a part of the field of view, and a
    // pattern rule turns stripes into cycles per degree, so both depend on the screen and the
    // distance.
    if patterns || entries.iter().any(|entry| entry.result.window.is_some()) {
        let _ = writeln!(text, "Assumed: {assumption}.");
        let _ = writeln!(
            text,
            "To check your own screen, add --screen-mm <width>x<height> --viewing-distance-mm \
             <distance>, in mm."
        );
    }
}

/// How many interpretations the verdicts rest on, each counted once, and that the reports list
/// them.
fn interpretations(text: &mut String, entries: &[Entry]) {
    let mut seen: Vec<&str> = Vec::new();
    for interpretation in entries
        .iter()
        .flat_map(|entry| &entry.result.interpretations)
    {
        if !seen.contains(&interpretation.id.as_str()) {
            seen.push(&interpretation.id);
        }
    }
    let _ = writeln!(
        text,
        "The verdicts rest on {} {} of the standards; the reports list each with its lenient \
         reading.",
        seen.len(),
        if seen.len() == 1 {
            "interpretation"
        } else {
            "interpretations"
        }
    );
}

#[cfg(test)]
mod tests {
    use super::sentences;

    #[test]
    fn a_notice_is_split_into_its_sentences_and_a_time_stays_whole() {
        let notice = "One slot holds no frame, at 0:00.07. Each such slot lost its frame. A lost \
                      frame can flash, so a pass says nothing about it.";

        assert_eq!(
            sentences(notice).collect::<Vec<_>>(),
            [
                "One slot holds no frame, at 0:00.07.",
                "Each such slot lost its frame.",
                "A lost frame can flash, so a pass says nothing about it.",
            ]
        );
        // A sentence can start with the name seizurecheck, in lower case.
        assert_eq!(
            sentences("Together they are. seizurecheck measures it.").collect::<Vec<_>>(),
            ["Together they are.", "seizurecheck measures it."]
        );
        assert_eq!(sentences("").count(), 0);
        assert_eq!(sentences("No stop").collect::<Vec<_>>(), ["No stop"]);
    }
}
