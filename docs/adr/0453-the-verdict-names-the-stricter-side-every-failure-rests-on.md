---
status: accepted
date: 2026-12-20
decision-makers: [martinfrancois, implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# The verdict names the stricter side every failure rests on

## Context and Problem Statement

Where a standard's text is silent, seizurecheck sometimes reads it so that more videos fail and
evaluates the reading under which fewer do. Under each failure the HTML report says whether the
failure rests on such a reading alone
([ADR 0165](0165-a-failure-says-which-interpretations-it-rests-on.md)). The verdict line, in the
summary and in the HTML report, says only "fail". A reader who stops at the verdict cannot tell a
fail that every reading of the text gives from one that only the stricter side gives.

On 2026-12-01 martinfrancois weighed a third result for such a fail and decided against it. A
measurement for that decision found no real-footage verdict and 32 Ofcom results on the Trace
Center media that a third result would have moved, 28 of them on videos the Trace Center lists as
failing. The decision: keep two results, pass and fail, and name the reading next to the verdict
([issue 384](https://github.com/martinfrancois/seizurecheck/issues/384)).

Which readings count, and where does the verdict name them?

## Decision Drivers

* A video keeps one verdict per standard, a pass or a fail. No verdict, exit code or JSON value
  changes.
* The line names only a reading where the text is silent and seizurecheck takes the stricter
  side. A choice of how to measure, and a reading whose lenient side leaves out a rule the text
  states, are no such reading.
* The summary stays short ([ADR 0355](0355-the-summary-gives-the-answer-first-and-leaves-the-details-to-the-reports.md),
  [ADR 0362](0362-the-summary-is-one-aligned-line-per-rule-set-in-the-readers-order.md)).
* Only a reading seizurecheck evaluates can say what a failure rests on.

## Considered Options

* Name the stricter side next to the fail, in the summary and in the HTML report
* A third result for a fail that rests on a stricter side
* Leave the verdict line as it is

## Decision Outcome

Chosen option: "Name the stricter side next to the fail, in the summary and in the HTML report",
the form martinfrancois chose on 2026-12-01.

The class is a property of the lenient reading in
`crates/seizurecheck-core/src/rule_set/interpretation.rs`, `LenientReading::takes_the_stricter_side`,
a match without a wildcard, so a new lenient reading has to be placed in it:

* The stricter side: the leading-edge allowance read for either direction
  (`pacing-follows-from-the-count`, `ofcom-pacing-follows-from-the-count`), ITU-R's pattern areas
  read into the NHK/JBA text (`nhk-jba-pattern-numbers-from-itu-r`), a pattern over a
  recommendation as a failure (`pattern-recommendation-is-a-failure`), changing tiles counted
  toward the stationary limit (`changing-tiles-count-toward-the-stationary-limit`), the
  relaxed duration from the start of the second (`relaxed-duration-from-the-start-of-the-second`),
  and a pixel's last direction that expires after the counting window
  (`runs-in-a-half-open-second`), the stricter of two limits no text gives, as
  [ADR 0157](0157-a-pixels-last-direction-expires-after-the-counting-window.md) decided.
* No stricter side: the red share in BT.709 primaries, and the three pattern-scan readings
  (`held-textured-stripes`, `held-dot-rectangle`, `bounded-flat-stripe-turns`), which are choices
  of how to measure; and the
  readings whose lenient side leaves out the red rule or the pattern rule of the text
  (`red-flash-by-the-iso-definition`, `four-rule-sets-judge-patterns`).

An interpretation whose lenient reading seizurecheck does not evaluate is never named, since no
failure can rest on it. Issue 384 gives `nine-frames-are-360-ms` as an example; since
[ADR 0449](0449-the-leading-edge-allowance-is-read-leniently-in-either-direction.md) its reading is
not evaluated, and the either-direction allowance it gave way to is named in its place. The
interpretations the command line adds, the decoder's and the second display of a file that states
a display gamma, are no stricter side.

A fail names the stricter sides that every failure rests on, each by its applied reading with its
identifier in parentheses, as [ADR 0166](0166-report-sentences-name-an-interpretation-by-its-reading.md)
names an interpretation:

* The summary gives it on the rule set's first row, before the failures: "every failure rests on
  the stricter side seizurecheck takes where the text is silent: the allowance applies only when
  the rises and the falls are both far enough apart (ofcom-pacing-follows-from-the-count)". Two or
  more read "every failure rests on each of these stricter sides seizurecheck takes where the text
  is silent:" and are joined by semicolons.
* The HTML report gives the same words as a sentence under the verdict, in the list of verdicts
  and in the rule set's section.
* The JSON report is unchanged. Each failure already lists in `rests_on` what it rests on, and
  each interpretation its `lenient_reading`. The class travels to the HTML report in a field the
  JSON leaves out.

A fail with one failure that rests on none of them names nothing, and so does a pass.

### Consequences

* Good, because the verdict line says when a fail comes from the stricter side alone, and the
  video keeps one verdict per standard.
* Good, because a new lenient reading cannot be added without a decision on its class.
* Bad, because the summary, which left the lenient readings to the reports, now carries one of
  their findings.
* Neutral, because the analysis version stays as it is: no verdict changes.

### Confirmation

`the_stricter_sides_are_the_readings_of_points_the_text_is_silent_on` in
`crates/seizurecheck-core/tests/rule_set.rs` pins the class.
`a_fail_names_the_stricter_side_every_failure_rests_on` in
`crates/seizurecheck-report/tests/html.rs` pins the words and the cases that name nothing, and
`a_failure_that_rests_on_an_interpretation_alone_says_so_in_every_report` in
`crates/seizurecheck-cli/tests/findings.rs` checks the summary and the HTML report of a real run.
The same change adds `leading-edge-spacing-on-synchronized-red`, which the analysis adds to a
synchronized red failure, to the table of ADR 0165, and the record test now reads it.

## Pros and Cons of the Options

### Name the stricter side next to the fail, in the summary and in the HTML report

The fail stays a fail, and a line next to it names the reading every failure rests on.

* Good, because it keeps two results.
* Good, because the reader sees why a fail may not hold under another reading without opening the
  failures.
* Bad, because the summary row of such a fail grows by a line or two.

### A third result for a fail that rests on a stricter side

A result besides pass and fail, for a fail that every failure owes to a stricter side.

* Good, because a script could tell the two kinds of fail apart by the result alone.
* Bad, because a video would no longer have one pass or fail per standard, and 32 Ofcom results on
  the Trace Center media would move, 28 of them on videos the Trace Center lists as failing.

### Leave the verdict line as it is

The verdict line says only "fail", and the failures say what they rest on.

* Good, because it costs nothing.
* Bad, because a fail from the stricter side alone looks like any other until the reader opens
  the failures.
