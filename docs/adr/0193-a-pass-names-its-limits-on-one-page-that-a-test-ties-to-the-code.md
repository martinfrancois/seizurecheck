---
status: accepted
date: 2026-11-16
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13, on the coordinator's brief for [issue 165](https://github.com/martinfrancois/seizurecheck/issues/165)"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A pass names its limits on one page that a test ties to the code

## Context and Problem Statement

seizurecheck gives a definite pass or fail per rule set and analysis version, and never calls a video
harmless ([ADR 0007](0007-definite-verdict-per-standard-and-version.md)). A pass ended with one
sentence, "seizurecheck does not check flashes on a moving object yet, so a pass says nothing about
them", and a reader takes that for the whole list of what a pass leaves out
([ADR 0159](0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md)).

An audit before the repository goes public counted 27 known cases where seizurecheck can pass what a
text may fail, or judges other pictures than a player shows. A report named 2. The rest were in the
table of [ADR 0165](0165-a-failure-says-which-interpretations-it-rests-on.md), which marks seven
applied readings as the lenient ones without a user page that repeats it, in the "Known limits" of
the pattern model, a page for maintainers, and in open issues. One case was written nowhere:
flashing over the whole frame that takes three frames at 30 frames per second to rise passes all six
rule sets, because a change counts only when it reaches the critical difference within 66 ms
([ADR 0043](0043-a-transition-reaches-the-critical-difference-within-66-ms.md),
[issue 165](https://github.com/martinfrancois/seizurecheck/issues/165)).

Where does a reader of a pass find every known limit of it, and how does that list stay true as
the code changes?

## Decision Drivers

* A reader of a pass must be able to find every known case it does not cover, from the report
  itself.
* The report must not read as if its not-checked sentence were the whole list.
* The class of an interpretation lives in the code, in `RuleSet::lenient_of`. A second copy of it
  must not drift.
* The JSON report is a versioned contract
  ([ADR 0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md)), and the smoke
  test pins one digest of it for every build of a version
  ([ADR 0138](0138-every-release-archive-checks-a-generated-video-against-a-pinned-digest.md)).
* Open issues change faster than the code's classes and no test can see them.

## Considered Options

* One page, linked from every report, held to the code by a test
* Every case in the report itself
* Lenient-reading notes per interpretation in each verdict
* The page alone, with no test

## Decision Outcome

Chosen option: "One page, linked from every report, held to the code by a test", because it puts
every case in one place a reader of any report reaches in one step, and the test catches the
cases the code knows of when they change.

* `docs/what-a-pass-does-not-cover.md` opens with what a pass is: a verdict under the listed
  readings, on the pictures FFmpeg decodes, and nothing more. Then one row per case in four
  groups: what seizurecheck does not look for, readings that can pass what another reading fails,
  open defects where a pass can be wrong, and pictures a player may show differently. Each row
  says what seizurecheck does, what a stricter reading or a player would do, the rule sets it touches
  and the record or issue.
* The summary and the HTML report keep the sentence of what seizurecheck does not check and add that
  these are not the only cases a pass does not cover and that the page lists every known one.
  `seizurecheck_report::what_a_pass_does_not_cover_url()` gives the address at the same Git reference
  as the record links ([ADR 0161](0161-a-release-links-the-decision-records-at-its-tag.md)).
* The JSON report gives `what_a_pass_does_not_cover`, the page's path from the repository root, as
  its interpretations give their `record`. A URL would differ between a release build and any
  other build of the same version and break the smoke test's one digest. The field is an addition,
  so the schema goes from 2.4 to 2.5.
* A test fails when the code classes an applied reading as the lenient one and the page's group of
  readings that can pass what another reading fails has no row for it with the same rule sets, when
  a not-checked entry has no row in the group of what seizurecheck does not look for, and when a row
  names an interpretation the code does not have.
* An issue that finds a case where a pass can be wrong, or where a player shows other pictures,
  gets its row in the pull request that files or finds it, and the pull request that closes the
  issue removes the row. `docs/agents/documentation-and-writing.md` holds the rule.

What was left out of the audit's 27 cases, and what was added, after each was checked against the
code at e06bed5:

* Trace's limit for a television of unknown size, 25% of the screen, is not applied
  ([ADR 0049](0049-flash-area-windows-scale-with-the-frame.md)). It has no row: no video was found
  that the window seizurecheck applies passes and that limit fails, since the window of 416 by 416
  CSS pixels holds 43,264 of the 2,073,600 pixels of a 1920 by 1080 frame.
* Issue 56 and `hdr-reading-for-pq-and-hlg-content` are the same case and share one row.
* The slow change and NHK/JBA's scene changes on 80% of the frame are readings a record chose, so
  they sit with the readings that can pass what another reading fails, not with what seizurecheck does
  not look for.
* Added: patterns on screen for less than 0.5 s, the overscan border, the default viewing
  condition, flashing near the limit for more than 5 s, rotation and pixel shape, the backdrop
  behind transparent pixels, a file with several video streams, frame times that repeat or step
  back, and MPEG slices that end in a zeroed byte
  ([issue 166](https://github.com/martinfrancois/seizurecheck/issues/166), filed the same day). Each is
  a reading, a decoder choice or an issue that a stricter reading or a player can turn against a
  pass.
* The group of readings holds every reading that a record chose and under which a video can pass
  that another reading fails, one that the text allows or the record weighed. A threshold that no
  source sets has no row: step 3 of the
  [four-step procedure](0015-four-step-procedure-for-interpretations.md) takes the strictest value
  that still passes harmless footage, so another value of it would be the more lenient one.

### Consequences

* Good, because a reader of any report reaches every known limit of a pass in one step.
* Good, because the readings the code classes as the lenient ones and the not-checked entries
  can't change without the page.
* Bad, because the rows of open defects depend on a habit, not on a test: an issue filed without
  its row leaves the page short until someone adds it.
* Bad, because a row's numbers, such as an issue's measurement, can go stale when a change moves
  them without fixing the issue.
* Neutral, because the JSON field names a path and a reader needs the repository and the tool
  version to open it.

### Confirmation

`the_page_of_what_a_pass_does_not_cover_has_a_row_for_every_applied_reading_that_is_the_lenient_one`,
`the_page_of_what_a_pass_does_not_cover_has_a_row_for_everything_a_report_names_as_not_checked`
and `the_page_of_what_a_pass_does_not_cover_names_only_interpretations_the_code_has` in
`crates/seizurecheck-core/tests/rule_set.rs` hold the page to the code.
`says_what_seizurecheck_does_not_check_yet_and_links_what_a_pass_does_not_cover` in
`crates/seizurecheck-report/tests/html.rs`, `names_the_page_of_what_a_pass_does_not_cover` in
`crates/seizurecheck-report/tests/json.rs` and
`the_summary_names_what_is_not_checked_and_links_what_a_pass_does_not_cover` in
`crates/seizurecheck-cli/tests/cli.rs` hold the reports.

## Pros and Cons of the Options

### One page, linked from every report, held to the code by a test

A page in `docs/` with a row per case, one link from each report, and a test that reads the page.

* Good, because the open defects and the decoder's cases fit, which no class in the code holds.
* Good, because the report stays short.
* Bad, because a reader has to follow a link.

### Every case in the report itself

The report prints every case under the verdicts, as it prints what seizurecheck does not check.

* Good, because nothing has to be opened.
* Bad, because 38 rows under every verdict bury the failures, and an issue that opens or
  closes would change the program, not only a page.

### Lenient-reading notes per interpretation in each verdict

Each interpretation in a verdict says when its applied reading is the lenient one.

* Good, because the note sits next to the interpretation it is about.
* Bad, because it covers 7 of the cases, not the ones that are not interpretations: open defects,
  the decoder's pictures, what seizurecheck does not look for.

### The page alone, with no test

The same page, kept true by review.

* Good, because nothing in the code changes.
* Bad, because a change that makes a reading the lenient one, or adds a not-checked entry, would
  leave the page short with nothing to say so.

## More Information

The slow-change row was rerun at e06bed5 with the commands of
[issue 165](https://github.com/martinfrancois/seizurecheck/issues/165): an animated PNG of 640 by 360
at 30 frames per second with the sRGB grey levels 0, 77, 110, 77 repeated passes all six rule sets
with exit code 0, and the same file with 0, 0, 110, 110 fails all six. Whether a second transition
detection should evaluate a reading without the 66 ms is
[issue 94](https://github.com/martinfrancois/seizurecheck/issues/94).
