---
status: accepted
date: 2026-12-07
decision-makers: [martinfrancois, implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# The summary gives the answer first and leaves the details to the reports

Narrowed by [ADR 0362](0362-the-summary-is-one-aligned-line-per-rule-set-in-the-readers-order.md): the summary is one aligned row per rule set by short name, in the reader's
order, with the values of a failure on its row and a footer of labelled values; the editions,
analysis versions, clauses, the flash definition and the count of interpretations move to the
reports.

Narrowed by [ADR 0453](0453-the-verdict-names-the-stricter-side-every-failure-rests-on.md): a
fail whose every failure rests on the stricter side of a point the text is silent on names that
reading on its row, the one finding of the lenient readings the summary gives.

Narrowed by [ADR 0431](0431-the-default-pattern-band-reaches-from-3-to-9-picture-heights.md):
patterns are seen from 3 to 9 picture heights by default, and the summary says so.

## Context and Problem Statement

The summary on standard output had grown with each record that added a sentence to it. On the
two demo clips of the README it took 71 lines for a pass and 121 for a fail, with lines up to
1,069 characters, 207 and 452 rows on a terminal 110 columns wide. The answer, how many rule
sets fail and what the exit code is, was nowhere in one line. Under each failure came the
lenient readings and the readings not evaluated, after the rule sets the list of every
interpretation in full, the evidence notes and the light model of each verdict
([issue 406](https://github.com/martinfrancois/seizurecheck/issues/406)).

What should the summary hold, and what only the reports? This record narrows
[ADR 0114](0114-the-summary-uses-the-words-of-the-html-report.md),
[ADR 0154](0154-the-command-checks-a-time-range-given-with-from-and-to.md),
[ADR 0165](0165-a-failure-says-which-interpretations-it-rests-on.md),
[ADR 0166](0166-report-sentences-name-an-interpretation-by-its-reading.md) and
[ADR 0289](0289-the-motion-note-says-that-a-failure-from-motion-alone-may-be-a-false-alarm.md)
for the summary. The reports keep everything those records give them.

## Decision Drivers

* A reader learns from the first line whether anything failed. A summary must never make a fail
  look like a pass or hide that something failed.
* For each failure it shows, the summary keeps what a person needs to act: which rule set, where
  (the time span), why (the clause and each measured value against its limit), and the motion hint
  where it applies.
* A pass fits one screen; each line of a failure fits 110 columns where the words allow. A film
  that fails hundreds of times does not print hundreds of failures.
* Nothing is lost: what leaves the summary stays in the JSON and the HTML report.
* martinfrancois's direction of 2026-12-07: the terminal prints a summary and the detail goes into a
  report file; no interpretation list and no lenient-reading sentences on screen; one line on
  what a flash is; the assumed viewing condition, which a user can change and which can change a
  verdict, and how to change it. Under that direction the coordinator decided on 2026-12-07 that
  each failing rule set shows its verdict with its number of failures and only its first failure
  in time, then how many more the report holds, a choice that is easy to change later.
* The README's demo shows the prompt, the command and the whole result for the failing clip in a
  window of at most 48 rows.
* The JSON report is a published format and the analysis does not change.

## Considered Options

* Answer first, one fact per line, details in the reports
* The old summary with a line of counts added on top
* A summary flag: short by default, the old summary with `--verbose`
* Every failure on screen
* The first three failures of each rule set on screen
* The first failure on screen, and an option that prints every failure

## Decision Outcome

Chosen option: "Answer first, one fact per line, details in the reports", because it is the one
that fits a pass on one screen and keeps every fact a person needs to act on a failure, while the
reports keep the rest without a second way to print them.

The summary is, in this order:

1. "6 rule sets checked: 6 fail, 0 pass. Exit code 1.", in the words of the HTML report's own
   counts. A check of a time range then says, one sentence per line, what was checked, where the
   reading began and that each verdict covers the range only.
2. Each rule set's line with its verdict in words, as before, and for a rule set that fails its
   number of failures: "ITU-R BT.1702-3 (11/2023), analysis version 1: fail (4 failures)". Under it
   the first failure in time, with its kind, time span and clause on one line, and under that each
   limit, measurement, area, pattern finding and recommendation note on a line of its own, in the
   HTML report's words. Where the failure has balanced transitions, two lines say the share, that
   it may be a false alarm if motion alone made them, that it is real if an area flashes, that
   they count as flashing either way and that the report's stills show which. When a rule set has
   more failures, "and 1 more failure: see the report." or "and N more failures: see the report."
   follows; without an HTML report, as with `--no-html`, the line ends "run again with --json - to
   list every failure." instead. seizurecheck has no order of severity between failures, so the
   one shown is the earliest; a flash failure comes before a pattern failure that starts at the
   same time. Each warning follows, one sentence per line.
3. "Two transitions, one up and one down in luminance or into and out of saturated red, make one
   flash.", a sentence the HTML report now gives too.
4. The viewing condition: "Assumed: the video fills a 1920 x 1080 CSS-pixel display; patterns are
   seen from 3.2 to 9 picture heights." and the options that state another, when a rule set with
   a window or a pattern rule relied on it, or the stated one. The part on patterns comes only
   when a rule set has a pattern rule, so a check under WCAG 2.3.1 alone names the display only. The values come from
   [ADR 0021](0021-viewing-condition-default-with-override.md),
   [ADR 0070](0070-a-stated-viewing-condition-is-a-screen-in-millimetres-seen-head-on.md) and
   [ADR 0339](0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md).
5. The notices about the file, one sentence per line.
6. How many interpretations the verdicts rest on, in one line that says the reports list each
   with its lenient reading, and what seizurecheck does not check yet.
7. Links to what a pass does not cover and to `docs/reading-the-output.md`, and last the path of
   the HTML report ([ADR 0356](0356-a-run-writes-the-html-report-without-being-asked.md)).

Only the reports give: the interpretations with their records, what each lenient reading does to
a failure and whether a rule set would pass under them, the readings not evaluated, the evidence
notes, and the photometric model with its fixed values, such as white at 200 cd/m2. A user cannot
set those values, so they explain a verdict but give the user nothing to change.

### Consequences

* Good, because the pass of the demo clip takes 19 lines and 20 rows at 110 columns, down from 71
  lines and 207 rows, and its first line is the answer.
* Good, because a failure still says where, when and why, one value per line.
* Bad, because a reader who wants to know whether a failure rests on an interpretation alone has to
  open a report.
* Good, because a film that fails hundreds of times takes one failure per rule set, and the
  verdict line with its count and the "more failures" line make plain that more failed.
* Bad, because the summary names where a video first fails, not every place. The HTML and the
  JSON report list every failure, and `--json -` prints them all on standard output.
* Neutral, because the summary is no published format; scripts read the JSON report.

### Confirmation

`the_summary_of_a_pass_starts_with_the_counts_and_fits_one_screen` and
`the_summary_of_a_fail_names_each_failure_under_its_rule_set` in
`crates/seizurecheck-cli/tests/reports.rs` pin the whole summary of a pass and of a fail, the line
count and the rows at 110 columns.
`a_rule_set_that_fails_more_than_once_shows_its_first_failure_and_counts_the_rest` checks the
count on the verdict line, the earliest failure, the line on the rest and that the JSON report
keeps all four; `a_rule_set_that_fails_once_shows_that_failure_and_nothing_more` and
`without_an_html_report_the_rest_of_the_failures_are_one_option_away` check the limit itself and
the line without an HTML report. `the_first_line_counts_passes_and_fails_and_gives_the_exit_code`
pins the first line, and the tests in `findings.rs` check that the lenient readings and the
interpretation words are in the reports and not in the summary.

## Pros and Cons of the Options

### Answer first, one fact per line, details in the reports

The summary keeps the verdicts with their counts of failures, the first failure of each rule set
and every warning with its values, and the facts a user can act on; the reports keep the rest.

* Good, because it meets every driver.
* Bad, because the lenient readings are one step further away.

### The old summary with a line of counts added on top

The first line gives the counts and the rest stays.

* Good, because nothing moves.
* Bad, because a pass still takes 207 rows, and martinfrancois asked for the detail in the report.

### A summary flag: short by default, the old summary with `--verbose`

The new summary by default, and the old one, with everything it held, behind an option.

* Good, because a reader who wants the old summary keeps it.
* Bad, because the command would keep two summaries in step with the reports, and the HTML report
  already shows all of it with the stills.

### Every failure on screen

Each failure gets its lines under its rule set, however many there are.

* Good, because the screen names every place a video fails.
* Bad, because the failing demo clip took 87 lines and a two-hour film with hundreds of failures
  would print hundreds of lines, which defeats a summary on screen with the detail in the report.

### The first three failures of each rule set on screen

Each failing rule set shows its count, its first three failures in time and how many more there
are.

* Good, because a reader sees more places where a video fails without opening a report.
* Bad, because it does not shorten a clip whose rule sets fail up to three times each: measured
  on 2026-12-07, the failing demo clip as MP4 still took 53 lines and 56 rows at 110 columns, more
  than the README demo's 48-row limit, and the one as APNG 71 lines and 74 rows.

### The first failure on screen, and an option that prints every failure

The summary as chosen, and an option such as `--all-failures` that lifts the limit.

* Good, because a reader who wants every failure in the terminal gets them in the summary's words.
* Bad, because it is a second way to print every failure: `--json -` already prints them all on
  standard output, and the HTML report lists them with their stills.

## More Information

Measured on 2026-12-07 with the release build, `--threads 8`, on the README's demo clips and a
real recording that fails (lines, longest line in characters, rows at 110 columns). "First
three" is the rejected step that showed three failures per rule set; "After" shows one:

| File | Before | First three | After |
| --- | --- | --- | --- |
| Demo clip that passes, as APNG and as MP4 | 71, 724, 207 | 19, 133, 20 | 19, 133, 20 |
| Demo clip that fails, as APNG | 121, 1,069, 452 | 71, 146, 74 | 44, 146, 47 |
| Demo clip that fails, as MP4 | 100, 969, 323 | 53, 146, 56 | 41, 146, 44 |
| Recording that fails, 6 rule sets | 99, 897, 310 | 45, 145, 49 | 43, 145, 47 |

With every failure on screen the failing APNG took 87 lines. The summary of the failing MP4 takes
44 rows, which with the prompt and the command fits the 48-row limit: its lines are the counts, 4
blank lines, 6 verdict lines, of which the ones of WCAG 2.3.1, ISO 9241-391 and the Trace Center
proposal take two rows each, 19 lines for the six failures shown, 3 lines on the failures left out,
and 8 lines after the rule sets. The verdict lines keep each rule set's full name and edition. The
longest lines are the verdict line of WCAG 2.3.1, with its name, edition and count of failures; the
recording also has a line of 142 characters, the last sentence of the note on frame slots that hold
no frame.
