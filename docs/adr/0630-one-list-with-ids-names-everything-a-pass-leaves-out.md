---
status: accepted
date: 2026-12-24
decision-makers: ["coding agent that coordinates the milestones to version 1.0.0 for martinfrancois; he has yet to confirm it"]
consulted: [interface review for issue 728, implementing coding agent]
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# One list with ids names everything a pass leaves out

## Context and Problem Statement

A pass can say nothing about a part of the file. The JSON report gave each such part a field of its own:
`not_checked`, a list of sentences, `fields_not_measured`, a sentence, and four objects under `video`. A cut
last picture, other video streams and the file outside a time range showed only in an interpretation or in
`time_range`.

[ADR 0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md) makes the next such field an
addition, which a reader may ignore. A program that read every field on the day it was written then reports a
plain pass after an update. The example of
[ADR 0550](0550-the-pipeline-example-is-a-node-program-that-reads-standard-output.md) first missed two of the
six fields in that way. A program also had to compare whole sentences to accept an entry of `not_checked`, so
a better wording would have broken it.

How does a program learn of everything a pass leaves out, also of what a later release adds
([issue 928](https://github.com/martinfrancois/seizurecheck/issues/928))?

## Decision Drivers

* A program written today treats an entry it doesn't know as a reason to look, without an update.
* A text can get better in any release.
* Nobody can leave a part out and forget to tell programs about it.
* The numbers of a part left out, such as how many pictures were dropped, stay where they are.

## Considered Options

* One list of entries with an id and a text
* An id for each entry of `not_checked`, and the other fields as they were
* A new major version of the schema for each new case

## Decision Outcome

Chosen option: "One list of entries with an id and a text", because one rule then covers every entry, known or
not.

* `not_covered` replaces `not_checked` and `fields_not_measured`. Each entry has an `id` for programs and a
  `text` for people. The reason that fields were not measured, or not to the end, ends the text of
  `flashes-between-fields`.
* An id keeps its meaning in every later release, and a text may change in any. A person should look at a pass
  that holds an id the reader does not know. The schema and the pages say so.
* The schema gives the ids as `examples` and not as an `enum`. A program whose types are generated from the
  schema then reads any id, so one that a later release adds reaches its rule for unknown ids and is no error
  while reading. It does not make an old schema fit a new report: `schema_version` is a constant, so a report
  is checked against the schema of its own version, as
  [ADR 0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md) says.
* The fields under `video` stay for the numbers. `Report::new` refuses a report in which such a field and the
  list disagree, an interlaced one without `flashes-between-fields` whose fields were not measured, and an id that
  is there twice. The code names every field of `video` there, so a new one does not compile until someone has
  decided whether it names a part left out.
* `last-picture-left-out`, `other-video-streams` and `outside-the-time-range` are entries too, because a pass
  says nothing about them either.
* What holds for every file and only some rule sets stays where it is: `pattern_rule` says that a rule set has
  no limit on patterns, and the page of
  [ADR 0193](0193-a-pass-names-its-limits-on-one-page-that-a-test-ties-to-the-code.md) lists the known cases that
  no file shows. `moving-flashes` stays in every report, as in
  [ADR 0159](0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md).
* The HTML report says what it said. Its sentence on what is not checked, and that of the summary, take the
  entries that are a kind of flashing. The summary said nothing of a cut last picture, so it now has a line for
  it, as for a start left out.
* A time range that holds every frame, such as `--from 0`, leaves nothing out and gets no entry.

### Consequences

* Good, because a program needs one loop and a list of the ids it accepts.
* Good, because a new entry is an addition that an older program handles by itself.
* Bad, because the same part stands twice in a report, in the list and with its numbers under `video`.
* Bad, because a service that holds back every unknown id gets more passes to look at after an update that adds
  one.

### Confirmation

`crates/seizurecheck-report/tests/not_covered.rs` holds what `Report::new` refuses, the ids on the page and in
the schema. `the_report_lists_everything_a_pass_does_not_cover` in `crates/seizurecheck-cli/tests/reports.rs`
checks a file for each id and an ordinary file. `crates/seizurecheck-cli/tests/pipeline.rs` runs the example on
files with a part left out and with an id it does not know.

## Pros and Cons of the Options

### One list of entries with an id and a text

`not_covered` holds an entry for each case, whatever kind it is.

* Good, because the rule for an unknown entry can be stated once and holds for good.
* Bad, because it breaks every reader of the two fields it replaces. Before version 1.0.0 that is allowed
  ([ADR 0357](0357-breaking-changes-stay-allowed-until-1-0-0.md)).

### An id for each entry of `not_checked`, and the other fields as they were

A program can compare the entries of `not_checked`, and each other case keeps its field.

* Good, because fewer readers break.
* Bad, because a program still has to know each field under `video`, and misses the next one.

### A new major version of the schema for each new case

A new case counts as a breaking change, so a program that checks the version stops at it.

* Good, because no program can miss a case: it stops at the new version.
* Bad, because every program stops, also for the many files without it.
