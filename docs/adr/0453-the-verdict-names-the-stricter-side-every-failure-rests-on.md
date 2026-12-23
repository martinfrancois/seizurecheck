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
  (`pacing-follows-from-the-count`, `ofcom-pacing-follows-from-the-count`), Ofcom's 9 frames read as
  360 ms (`nine-frames-are-360-ms`), a flash that counts wherever its object moves
  (`a-flash-that-moves-counts`), since no text says whether each change must be in the same place
  ([ADR 0465](0465-a-flash-that-moves-is-counted-over-the-whole-frame.md)), an inversion of the
  NHK/JBA guideline that counts however long it takes (`an-inversion-counts-however-long-it-takes`),
  since the guideline gives no time for one ([ADR
  0530](0530-an-inversion-counts-however-long-it-takes.md)), ITU-R's pattern areas read into the
  NHK/JBA text (`nhk-jba-pattern-numbers-from-itu-r`), a pattern over a recommendation as a failure
  (`pattern-recommendation-is-a-failure`), changing tiles counted toward the stationary limit
  (`changing-tiles-count-toward-the-stationary-limit`), the relaxed duration from the start of the
  second (`relaxed-duration-from-the-start-of-the-second`), and a pixel's last direction that
  expires after the counting window (`runs-in-a-half-open-second`), the stricter of two limits no
  text gives, as [ADR 0157](0157-a-pixels-last-direction-expires-after-the-counting-window.md)
  decided.
* No stricter side: the red share in BT.709 primaries, and the three pattern-scan readings
  (`held-textured-stripes`, `held-dot-rectangle`, `bounded-flat-stripe-turns`), which are choices
  of how to measure; and the
  readings whose lenient side leaves out the red rule or the pattern rule of the text
  (`red-flash-by-the-iso-definition`, `four-rule-sets-judge-patterns`).

An interpretation whose lenient reading seizurecheck does not evaluate is never named, since no
failure can rest on it. The interpretations the command line adds are no stricter side either: the
decoder's concern how a file is played, and the second display of a file that states a display gamma
is a choice of how to measure it.

A fail names the stricter sides that every failure rests on. Where one failure rests on one stricter
side and another failure on a different one, no reading explains the fail, and it names none. So a
video that fails both on a flash that moves and on one that stands still names the moving reading
only when every failure rests on it.

A flash that moves and breaks the limit during a failure counted pixel by pixel is left out of the
failures, because it is mostly the same flash (ADR 0465). It can also be another one, and then it
rests on none of the readings the listed failure rests on. So the verdict names nothing when such a
flash reaches outside the bounds of the failure. The comparison is on whole cells, in which the
moving flashes are measured. It takes in every change that the count of ADR 0465 links into a row
over the limit, not only those of the largest flash, which is the one a failure reports. This leaves
a reading out in some videos where every flash rests on it, such as one with other motion in the
frames in which the area flashes. A second flash that moves inside the bounds of the failure, or
changes in the same cells and frames as it, is not told apart from it, so there the verdict can name
a reading that does not explain that flash.

Each reading is named by its applied reading with its identifier in parentheses, as
[ADR 0166](0166-report-sentences-name-an-interpretation-by-its-reading.md) names an interpretation:

* The summary gives it on the rule set's first row, before the failures: "every failure rests on
  the stricter side seizurecheck takes where the text is silent: the 9 frames are 360 ms, 9 frames at
  25 frames per second (nine-frames-are-360-ms)". Two or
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
`crates/seizurecheck-cli/tests/findings.rs` checks the summary and the HTML report of a real run,
as `a_flash_that_moves_across_the_picture_fails_and_says_so_in_every_report` does for a flash that
moves. `a_flash_that_moves_beside_the_failure_leaves_the_verdict_without_a_stricter_side` holds the
flash that the failures leave out.
The same change adds `leading-edge-spacing-on-synchronized-red`, which the analysis adds to a
synchronized red failure, to the table of ADR 0165, and the record test now reads it.

## Pros and Cons of the Options

### Name the stricter side next to the fail, in the summary and in the HTML report

The fail stays a fail, and a line next to it names the reading every failure rests on.

* Good, because it keeps two results.
* Good, because the reader sees why a fail may not hold under another reading without opening the
  failures.
* Bad, because the summary row of such a fail grows by three to five lines.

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
