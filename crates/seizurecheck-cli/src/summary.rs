//! The plain-text summary on standard output. Its first line is the answer: whether the video
//! fails and how many rule sets it fails, and the exit code. Then one aligned block per rule set
//! in the order of `RULE_SETS`, by its short name: its verdict, and for a fail the time span of
//! its first failure, what failed with each measured value against its limit, and how many more
//! failures the reports hold; under it each warning. Then a footer of labelled lines: the frame
//! count and format of the video, what about the file the verdicts do not cover, the viewing
//! condition, what seizurecheck does not check, where the full report is and where the output
//! is explained. The editions, analysis versions, clauses, how transitions make flashes, the
//! interpretations and their lenient readings, the evidence notes and the photometric model are
//! in the HTML and JSON reports. Why:
//! `docs/adr/0362-the-summary-is-one-aligned-line-per-rule-set-in-the-readers-order.md`, which
//! narrows `docs/adr/0355-the-summary-gives-the-answer-first-and-leaves-the-details-to-the-reports.md`,
//! and, for the line of the video,
//! `docs/adr/0430-the-report-states-the-frame-count-frame-rate-scan-codec-and-container.md`.
//!
//! A verdict is a symbol and a word, ✘ fail or ✔ pass, so the summary reads the same without
//! colour. The verdict line and the rule sets' names are bold, and a verdict's symbol is red or
//! green in the terminal's own colours; whether the styles reach the terminal is decided where
//! the summary is written.

use std::fmt::Write as _;

use anstyle::{AnsiColor, Style};
use seizurecheck::{Checked, terminal};
use seizurecheck_report::{NotCoveredId, RuleSetResult, Verdict, ViewingCondition, WarningKind};

/// The width the summary fits where its words allow: lines wrap before it, each continuation
/// under the start of its column. A web address or a long file name is not broken.
const WIDTH: usize = 100;

/// The width of a footer label and the space after it.
const LABEL_WIDTH: usize = 13;

/// The narrowest column of words a wrap leaves, so that long names do not squeeze it to a word
/// a line.
const NARROWEST_WORDS: usize = 30;

/// What a failure's lines add to the share of its balanced transitions. The words of the
/// interpretation are in the reports only, so the words say themselves what the share can mean
/// and that it changes nothing. A reader who stops at the first line must take neither a false
/// alarm for a flash nor a flash for a false alarm, see
/// `docs/adr/0289-the-motion-note-says-that-a-failure-from-motion-alone-may-be-a-false-alarm.md`.
const MOTION_OR_FLASHING: &str = "it may be a false alarm if motion alone made them, real if \
                                  an area flashes; they count as flashing either way, and the \
                                  report's stills show which";

/// The same words when no HTML report was written, so there are no stills to look at: how to get
/// them. `--no-html` leaves none, and neither does an automatic report no directory took.
const MOTION_OR_FLASHING_WITHOUT_REPORT: &str = "it may be a false alarm if motion alone made \
                                                 them, real if an area flashes; they count as \
                                                 flashing either way; run again with --html PATH \
                                                 to write the report whose stills show which";

/// How many failures of a rule set the summary shows, the earliest first. A film can fail
/// hundreds of times; the reports hold every failure, and the block counts the rest.
const SHOWN_FAILURES: usize = 1;

/// How to state a screen, with a 23-inch screen seen from 71 cm as the example. A stated screen
/// and distance check that one setup in place of the default's assumptions, see ADRs 0070 and
/// 0369.
const SET_YOURS: &str = "set yours (example): --screen 23in --distance 71cm";

/// Where the HTML report went.
#[derive(Debug)]
pub enum FullReport {
    /// To this path, as the summary prints it.
    At(String),
    /// Nowhere, for this reason.
    NotWritten(String),
    /// Nowhere any more, as its disk had no room for it and this summary.
    Removed,
    /// Nowhere, as `--no-html` asked.
    Off,
}

impl FullReport {
    /// Whether an HTML report was written, which is where the stills are.
    fn written(&self) -> bool {
        matches!(self, Self::At(_))
    }
}

/// The summary, with its styles. The caller strips them where colour is off.
pub fn text(checked: &Checked, full_report: &FullReport) -> String {
    let report = &checked.report;
    let results = report.rule_sets();
    let video = report.video();
    let time_range = report.time_range();
    let rows = rule_set_rows(results, full_report.written());
    let mut text = verdict_line(results, checked.exit_code(), &rows);
    // A verdict for a time range says nothing about the rest of the file, so this comes next.
    if let Some(range) = time_range {
        labelled(&mut text, "Checked", &range.in_brief_words());
    }
    // Nor does one for a recording whose start predicts from pictures the file does not hold.
    if let Some(start) = video.start_left_out {
        labelled(&mut text, "Left out", &start.in_words());
    }
    if let Some(dropped) = video.dropped_pictures {
        let words = dropped.in_words(&video.codec, time_range.is_some());
        labelled(&mut text, "Left out", &words);
    }
    let mut entries = report.not_covered().iter();
    if let Some(last) = entries.find(|entry| entry.id() == NotCoveredId::LastPictureLeftOut) {
        let words = format!("{}, and the verdicts say nothing about it.", last.text());
        labelled(&mut text, "Left out", &words);
    }
    text.push('\n');
    for row in &rows.lines {
        let _ = writeln!(text, "{row}");
    }
    text.push('\n');
    labelled(
        &mut text,
        "Video",
        &video.in_brief_words(time_range.is_some()),
    );
    for notice in &checked.notices {
        labelled(&mut text, "Note", notice);
    }
    screen(&mut text, results, report.viewing_condition());
    if !report.not_checked().is_empty() {
        labelled(
            &mut text,
            "Not checked",
            &format!(
                "{}; a pass says nothing about them",
                report.not_checked().join(" or ")
            ),
        );
        continued(
            &mut text,
            &seizurecheck_report::what_a_pass_does_not_cover_url(),
        );
    }
    text.push_str(&report_line(checked, full_report));
    labelled(
        &mut text,
        "Help",
        &seizurecheck_report::reading_the_output_url(),
    );
    text
}

/// The value labelled "Report": where the HTML report is, or why there is none.
pub fn report_line(checked: &Checked, full_report: &FullReport) -> String {
    let mut text = String::new();
    let none = match full_report {
        // A path can hold control characters, which a terminal would act on, and spaces, at its
        // start or in a row, that name another file once collapsed, so it stands as it is.
        FullReport::At(path) => {
            let _ = writeln!(text, "{:LABEL_WIDTH$}{}", "Report", terminal::line(path));
            return text;
        }
        FullReport::NotWritten(reason) => format!(
            "not written, as no directory took it ({}); give one with --html PATH",
            terminal::line(reason)
        ),
        FullReport::Removed => "removed again, as its disk has no room for it and this summary; \
                                give one with --html PATH"
            .to_owned(),
        FullReport::Off => "not written, as --no-html asked".to_owned(),
    };
    let every_failure = every_failure(checked.report.rule_sets());
    labelled(&mut text, "Report", &format!("{none}{every_failure}"));
    text
}

/// How to list the failures the summary leaves out, when no HTML report holds them.
fn every_failure(results: &[RuleSetResult]) -> &'static str {
    if results
        .iter()
        .any(|result| result.failures.len() > SHOWN_FAILURES)
    {
        "; run again with --json - to list every failure"
    } else {
        ""
    }
}

/// The first line: the answer, in bold, and the exit code at the right edge of the rule sets'
/// lines.
fn verdict_line(results: &[RuleSetResult], exit_code: u8, rows: &Rows) -> String {
    let checked = results.len();
    let failing = results
        .iter()
        .filter(|result| result.verdict == Verdict::Fail)
        .count();
    let noun = if checked == 1 {
        "rule set"
    } else {
        "rule sets"
    };
    let (answer, verdict) = if failing > 0 {
        (
            format!("Fails {failing} of {checked} {noun}"),
            Verdict::Fail,
        )
    } else {
        (
            format!("Passes {checked} of {checked} {noun}"),
            Verdict::Pass,
        )
    };
    let exit = format!("exit code {exit_code}");
    let gap = rows
        .width
        .saturating_sub(2 + width(&answer) + width(&exit))
        .max(2);
    let colour = verdict_style(verdict);
    let bold = Style::new().bold();
    format!(
        "{colour}{}{colour:#} {bold}{answer}{}{exit}{bold:#}\n",
        symbol(verdict),
        " ".repeat(gap)
    )
}

/// The lines of the rule sets, and the width of the widest.
struct Rows {
    lines: Vec<String>,
    width: usize,
}

/// The paragraphs of a failure's row: what failed, the timecodes and frames it spans, and the
/// motion note.
fn failure_paragraphs(
    failure: &seizurecheck_report::Failure,
    words_width: usize,
    html_report: bool,
) -> Vec<Vec<String>> {
    let mut paragraphs = vec![values(&failure.in_brief_words(), words_width)];
    paragraphs.extend(
        failure
            .frames_in_words()
            .map(|frames| values(&frames, words_width)),
    );
    if let Some(share) = failure.balanced_transitions_in_words() {
        let note = if html_report {
            MOTION_OR_FLASHING
        } else {
            MOTION_OR_FLASHING_WITHOUT_REPORT
        };
        paragraphs.push(atoms(&format!("{share}: {note}")));
    }
    paragraphs
}

/// One block per rule set: its symbol, short name and verdict word, then for a fail the time
/// span of its first failure and what failed, and under that each warning, the spans and the
/// words each in a column of their own. `html_report` says whether a report was written to hold
/// the stills the motion note points at.
fn rule_set_rows(results: &[RuleSetResult], html_report: bool) -> Rows {
    let names: Vec<&str> = results
        .iter()
        .map(|result| result.short_name.as_str())
        .collect();
    let name_width = names.iter().map(|name| width(name)).max().unwrap_or(0);
    let span_width = results.iter().map(widest_span).max().unwrap_or(0);
    // Symbol, name, verdict word and the spaces between them.
    let lead = 2 + name_width + 2 + 4 + 2;
    let words_width = WIDTH
        .saturating_sub(lead + span_width + 2)
        .max(NARROWEST_WORDS);
    let mut rows = Rows {
        lines: Vec::new(),
        width: 0,
    };
    for (result, name) in results.iter().zip(&names) {
        let style = verdict_style(result.verdict);
        let bold = Style::new().bold();
        let head = format!(
            "{style}{}{style:#} {bold}{name}{bold:#}{}  {}",
            symbol(result.verdict),
            " ".repeat(name_width - width(name)),
            match result.verdict {
                Verdict::Pass => "pass",
                Verdict::Fail => "fail",
            }
        );
        let more = result.failures.len().saturating_sub(SHOWN_FAILURES);
        // The first row of a block starts with the head, every other with spaces as wide.
        let mut head = Some(head);
        let mut row = |span: String, paragraphs: Vec<Vec<String>>| {
            let start = head.take().unwrap_or_else(|| " ".repeat(lead - 2));
            let indent = " ".repeat(lead + span_width + 2);
            let lines = paragraphs
                .iter()
                .flat_map(|paragraph| wrap(paragraph, words_width))
                .enumerate()
                .map(|(index, line)| {
                    if index == 0 {
                        format!("{start}  {span:span_width$}  {line}")
                    } else {
                        format!("{indent}{line}")
                    }
                });
            rows.lines.extend(lines);
        };
        // A fail whose every failure rests on the stricter side of a point the text is silent on
        // names it on the head row, see
        // docs/adr/0453-the-verdict-names-the-stricter-side-every-failure-rests-on.md.
        if let Some(sides) = result.stricter_sides_in_words() {
            row(String::new(), vec![atoms(&sides)]);
        }
        for failure in shown_failures(result) {
            let mut paragraphs = failure_paragraphs(failure, words_width, html_report);
            if more > 0
                && let Some(last) = paragraphs.last_mut()
            {
                last.push(format!(
                    "  +{more} more {}",
                    if more == 1 { "failure" } else { "failures" }
                ));
            }
            row(span(failure.start, failure.end), paragraphs);
        }
        for warning in &result.warnings {
            let mut paragraphs = vec![atoms(&warning.in_brief_words())];
            paragraphs.extend(
                warning
                    .frames_in_words()
                    .map(|frames| values(&frames, words_width)),
            );
            row(span(warning.start, warning.end), paragraphs);
        }
        for largest in shown_areas(result) {
            let mut paragraphs = vec![atoms(&largest.in_brief_words())];
            paragraphs.extend(
                largest
                    .frame_in_words()
                    .map(|frame| values(&frame, words_width)),
            );
            row(largest.at.in_words(), paragraphs);
        }
        if let Some(head) = head {
            rows.lines.push(head);
        }
    }
    rows.width = rows
        .lines
        .iter()
        .map(|line| width(&strip(line)))
        .max()
        .unwrap_or(0);
    rows
}

/// The width of the widest time span in the rows of `result`.
fn widest_span(result: &RuleSetResult) -> usize {
    shown_failures(result)
        .map(|failure| span(failure.start, failure.end))
        .chain(
            result
                .warnings
                .iter()
                .map(|warning| span(warning.start, warning.end)),
        )
        .chain(shown_areas(result).map(|largest| largest.at.in_words()))
        .map(|span| width(&span))
        .max()
        .unwrap_or(0)
}

/// The first failures of `result` in time.
fn shown_failures(result: &RuleSetResult) -> impl Iterator<Item = &seizurecheck_report::Failure> {
    result
        .failures_in_time_order()
        .into_iter()
        .take(SHOWN_FAILURES)
}

/// The largest flash areas of a pass, which say how close it came to the area limit. Beside a
/// failure they would read as a part of it, so a fail leaves them to the reports. A warning of a
/// flash of the same area gives it already.
fn shown_areas(
    result: &RuleSetResult,
) -> impl Iterator<Item = &seizurecheck_report::LargestFlashArea> {
    result
        .largest_flash_areas
        .iter()
        .flatten()
        .filter(|largest| {
            result.verdict == Verdict::Pass
                && !result.warnings.iter().any(|warning| {
                    warning.kind == WarningKind::LargeInView && warning.area == largest.area
                })
        })
}

/// A time span, such as `0:01.44–0:04.96`.
fn span(start: seizurecheck_report::Time, end: seizurecheck_report::Time) -> String {
    format!("{}–{}", start.in_words(), end.in_words())
}

/// The viewing condition, where a verdict depends on it: what was stated, or, when a rule set
/// relied on the default, what was assumed and how to state another. A rule set with a window
/// measured its area limit in a part of the field of view, and a pattern rule turns stripes into
/// cycles per degree, so both depend on the screen and the distance.
fn screen(text: &mut String, results: &[RuleSetResult], condition: &ViewingCondition) {
    let patterns = results.iter().any(|result| result.pattern_rule);
    let stated = !matches!(condition, ViewingCondition::Default { .. });
    if !stated && !patterns && results.iter().all(|result| result.window.is_none()) {
        return;
    }
    labelled(text, "Screen", &condition.in_brief_words(patterns));
    if !stated {
        continued(text, SET_YOURS);
    }
}

/// A footer line: the label, padded, and the value wrapped under the value's start.
fn labelled(text: &mut String, label: &str, value: &str) {
    for (index, line) in wrap(&atoms(value), WIDTH - LABEL_WIDTH)
        .into_iter()
        .enumerate()
    {
        let label = if index == 0 { label } else { "" };
        let _ = writeln!(text, "{label:LABEL_WIDTH$}{line}");
    }
}

/// A footer line that continues the one before it.
fn continued(text: &mut String, value: &str) {
    labelled(text, "", value);
}

/// The atoms of a failure's values for a column `column` wide: each value, which ends at a
/// comma, as one atom where it fits the column, else its words. A wrap then breaks between the
/// values, so "100%" stays with "of the frame".
fn values(text: &str, column: usize) -> Vec<String> {
    let mut atoms = Vec::new();
    for part in parts(text) {
        if width(part) <= column {
            atoms.push(part.to_owned());
        } else {
            atoms.extend(words(part));
        }
    }
    atoms
}

/// The words of `text` as atoms, each with the space before it, the first without. A limit in
/// parentheses, such as "(max 6)", stays one atom, so a wrap never parts a value from its limit.
fn atoms(text: &str) -> Vec<String> {
    // A notice can hold line breaks of its own; the wrap places the breaks.
    words(&text.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// `text` cut after each comma that a space follows, each part but the first starting with that
/// space.
fn parts(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    for (index, _) in text.match_indices(',') {
        if text[index + 1..].starts_with(' ') {
            parts.push(&text[start..=index]);
            start = index + 1;
        }
    }
    parts.push(&text[start..]);
    parts
}

/// The words of `part`, each with the space before it, a limit in parentheses as one word.
fn words(part: &str) -> Vec<String> {
    let pieces: Vec<&str> = part.split(' ').collect();
    let mut words: Vec<String> = Vec::new();
    let mut start = 0;
    while start < pieces.len() {
        let end = limit_end(&pieces, start);
        let word = pieces[start..=end].join(" ");
        match words.last() {
            // The space a part starts with comes before its first word.
            None if word.is_empty() => {}
            None if part.starts_with(' ') => words.push(format!(" {word}")),
            None => words.push(word),
            Some(_) => words.push(format!(" {word}")),
        }
        start = end + 1;
    }
    words
}

/// The widest limit in parentheses that stays one word, as "(any pixel over the count fails)"
/// does. Longer text in parentheses, such as the reason no directory took the report, wraps
/// between its words.
const WIDEST_LIMIT: usize = 40;

/// The index of the last of `pieces` in the limit in parentheses that starts at `start`, such as
/// "(max 6)", or `start` when no limit as narrow as [`WIDEST_LIMIT`] starts there.
fn limit_end(pieces: &[&str], start: usize) -> usize {
    if !pieces[start].starts_with('(') {
        return start;
    }
    let mut taken = 0;
    for (end, piece) in pieces.iter().enumerate().skip(start) {
        taken += width(piece) + usize::from(end > start);
        if taken > WIDEST_LIMIT {
            return start;
        }
        if piece.contains(')') {
            return end;
        }
    }
    start
}

/// Wrap a line of terminal text without splitting a word or URL.
pub(crate) fn wrap_line(text: &str, columns: usize) -> String {
    wrap(&atoms(text), columns).join("\n")
}

/// `atoms` in lines of at most `width` characters where each atom allows: an atom that starts a
/// line drops the spaces before it, and an atom wider than `width` gets a line of its own.
fn wrap(atoms: &[String], width_limit: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for atom in atoms {
        if !line.is_empty() && width(&line) + width(atom) > width_limit {
            lines.push(std::mem::take(&mut line));
        }
        if line.is_empty() {
            line.push_str(atom.trim_start());
        } else {
            line.push_str(atom);
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// The columns `text` takes: one a character. The summary's symbols, dashes and digits take one
/// column each in a terminal's font; a wide character in a path or a notice takes two, which only
/// moves a wrap.
fn width(text: &str) -> usize {
    text.chars().count()
}

/// `text` without its styles, to measure it.
fn strip(text: &str) -> String {
    anstream::adapter::strip_str(text).to_string()
}

/// The verdict's symbol: ✘ for a fail, ✔ for a pass.
const fn symbol(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Pass => "✔",
        Verdict::Fail => "✘",
    }
}

/// The colour of a verdict's symbol: red for a fail, green for a pass, both basic ANSI colours
/// that a terminal draws in its theme's own shades. Only the symbol takes it: in common default
/// themes these shades reach 2.2:1 against the background, too little for words, which keep the
/// theme's text colour. The symbol's shape and the word say the verdict without colour.
fn verdict_style(verdict: Verdict) -> Style {
    let colour = match verdict {
        Verdict::Pass => AnsiColor::Green,
        Verdict::Fail => AnsiColor::Red,
    };
    Style::new().fg_color(Some(colour.into()))
}

#[cfg(test)]
mod tests {
    use super::{atoms, values, wrap};

    #[test]
    fn words_wrap_before_the_width_and_a_long_word_keeps_its_line() {
        assert_eq!(
            wrap(&atoms("one two three four"), 9),
            ["one two", "three", "four"]
        );
        assert_eq!(
            wrap(&atoms("a https://example.org/long b"), 9),
            ["a", "https://example.org/long", "b"]
        );
        assert_eq!(
            wrap(&atoms("a\nnotice  with breaks"), 9),
            ["a notice", "with", "breaks"]
        );
        assert_eq!(wrap(&atoms(""), 9), Vec::<String>::new());
        assert_eq!(
            wrap(&atoms("seven (max 6) and more words"), 12),
            ["seven", "(max 6) and", "more words"]
        );
        // Text in parentheses wider than a limit, such as an error, wraps between its words.
        assert_eq!(
            wrap(
                &atoms("not written (a.html: Permission denied by the system (os error 13))"),
                30
            ),
            [
                "not written (a.html:",
                "Permission denied by the",
                "system (os error 13))"
            ]
        );
    }

    #[test]
    fn the_values_of_a_failure_wrap_between_values() {
        assert_eq!(
            wrap(
                &values("flashes: 7 (max 6), 100% of the frame (max 25%)", 30),
                30
            ),
            ["flashes: 7 (max 6),", "100% of the frame (max 25%)"]
        );
        // A value longer than the column wraps between its words.
        assert_eq!(
            wrap(&values("a long value of words, b", 9), 9),
            ["a long", "value of", "words, b"]
        );
    }
}
