# Design

## The page

`docs/what-a-pass-does-not-cover.md` opens with what a pass is: a verdict under the listed
readings, on the pictures FFmpeg decodes, and nothing more. Then four tables, one per group, each
row with the case, what seizurecheck does, what a stricter reading or a player would do, the rule sets
it touches (short names, as in the table of ADR 0165) and the record or issue. A row that is an
interpretation names its identifier in backticks in its first cell, so the test can find it.

Each row was checked against `main` before it was written: the interpretation classes in
`crates/seizurecheck-core/src/rule_set/interpretation.rs`, the pattern model's known limits and their
tests, the decoder's records, and each open issue. The slow-change row was rerun with the issue's
commands at e06bed5: the ramp passes all six rule sets, the square wave fails all six.

## One source for the facts the test checks

The test reads the class of each interpretation from `RuleSet::lenient_of` and the not-checked
entries from `seizurecheck_core::analysis::not_checked(true)`. Neither is written out a second time in
the test. It sits in `crates/seizurecheck-core/tests/rule_set.rs` next to the tests that hold ADR 0165's
table to the code, and reuses their short names of the rule sets.

The test checks one direction for each group: every lenient applied reading and every not-checked
entry has a row. It does not forbid other rows in those groups, since the page also holds readings
the code does not class as the lenient one but that a stricter reading of the text would fail
more often, such as the half second a pattern must be on screen. A row that names an
interpretation the code does not have fails the test.

## The address in the reports

`seizurecheck_report::what_a_pass_does_not_cover_url()` builds the address with the same Git
reference as the record links, `SEIZURECHECK_RECORDS_AT` or `main` (ADR 0161). The summary and the
HTML report both call it, so the reference is decided in one place.

The JSON report gives the path from the repository root, as its interpretations give their
`record`. A URL there would differ between a release build and any other build of the same
version, and the smoke test pins one digest of the JSON report for every build.

## The summary and the HTML sentence

The sentence that named what seizurecheck does not check read as the whole list. It keeps its words
and gains two sentences: these are not the only cases a pass does not cover, and the page lists
every known one. When nothing is listed as not checked, only the pointer to the page is left.
