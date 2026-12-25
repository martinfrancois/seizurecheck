---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The report says where the core's result is incomplete

Narrowed by [ADR 0165](0165-a-failure-says-which-interpretations-it-rests-on.md): a failure now
says which interpretations it rests on and whether the lenient readings seizurecheck evaluates remove
it, so `rests_on_interpretation` is no longer always false.

Narrowed by
[ADR 0148](0148-the-mapping-matches-the-cores-enums-without-a-wildcard-arm.md), which
replaces the bullet on `#[non_exhaustive]` enums, by
[ADR 0147](0147-the-command-offers-every-rule-set-and-a-failure-names-its-limit.md), which
fills `warnings` and splits overlapping count stretches, and by
[ADR 0149](0149-extended-flashing-is-timed-on-whole-frames.md), under which the core gives the
warning for extended flashing.

Narrowed by [ADR 0532](0532-a-failure-reports-its-highest-count.md): a failure's count is a lower
bound only where the core says so.

Narrowed by [ADR 0248](0248-whole-video-counts-require-the-rules-area.md): the count stretches cover
the whole video, not only the failures.

Narrowed by [ADR 0521](0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md):
an error of the mapping ends the run with code 3.

## Context and Problem Statement

The report's model ([ADR 0061](0061-report-crate-has-its-own-input-model.md)) asks for more than
the analysis core gives today:

* The transition count over time, for the chart. The core keeps a count only while a failure
  lasts, and there it stops at one more than the limit, because a verdict needs no more
  ([ADR 0066](0066-a-failure-is-an-unbroken-span-of-frames-over-the-area-limit.md)).
* For each failure, whether it rests on an interpretation alone, and which interpretations it
  relied on. The core lists the interpretations per rule set, not per failure.
* Warnings such as extended flashing. The core gives none.
* The end of a failure. The core gives its last frame, not the time that frame stops being
  shown.

How does the command fill the report without claiming what the core did not measure?

## Decision Drivers

* A report must not state a value the analysis did not find.
* A reader must be able to tell a count that is complete from one that is not.
* The core's result must be read from its data, so that a field the core adds is not lost.

## Considered Options

* Fill what the core gives, and say in the report what it does not cover
* Compute the missing values in the command
* Wait with the command until the core gives everything

## Decision Outcome

Chosen option: "Fill what the core gives, and say in the report what it does not cover",
because it ships a correct verdict now and every gap is visible in the report.

* The count stretches are the failures, each with the count the core stopped at, and the entry
  has `transition_counts_scope: failures_only`. The HTML report says under its chart that counts
  at or below the limit are not shown.
* A failure's measured count is `lower_bound: true`, shown as "at least 7 transitions".
* `rests_on_interpretation` is false and a failure names no interpretations of its own. The rule
  set's entry lists every interpretation the verdict relied on.
* `warnings` is empty.
* A failure ends at the time its last frame is shown.
* Under the Trace Center 2024 proposal the area limit applies to each transition, so a failure's
  area is its share of the frame against a limit of 0.
* A mapping test lists every field of the core's result with what the mapping does with it, and
  fails when the core gains a field the list does not name.
* The core marks its enums `#[non_exhaustive]`, so each match on one needs an arm for variants
  added later. That arm is a mapping error, so exit code 2, and a second test compares the
  variants the mapping knows with the core's source, so a new variant fails the tests before it
  reaches a run.

### Consequences

* Good, because every value in the report is one the core measured.
* Bad, because the chart of the HTML report shows only the failures until the core gives the
  count over time.
* Bad, because no failure is marked as resting on an interpretation alone, so the lenient
  reading of [ADR 0015](0015-four-step-procedure-for-interpretations.md) can't be read per
  failure yet.

### Confirmation

`every_field_of_the_core_s_result_is_mapped_or_left_out` and
`every_variant_of_the_core_s_enums_the_mapping_matches_is_mapped` in
`crates/seizurecheck-cli/src/mapping.rs`, and `a_failure_carries_its_measurements_area_and_the_lower_bound` in
`crates/seizurecheck-cli/tests/reports.rs`. When the core gives the count over time or the
interpretations per failure, that test fails on the new field, and this record is superseded.

## Pros and Cons of the Options

### Fill what the core gives, and say in the report what it does not cover

The command maps the core's result field by field and marks the gaps with the report's own fields:
the scope of the counts, the lower bound, and empty lists.

* Good, because nothing is invented.
* Bad, because the reports are less informative than their model allows.

### Compute the missing values in the command

The command counts transitions per pixel and second a second time to draw the full chart, and
judges which failure needs an interpretation.

* Good, because the chart would be complete.
* Bad, because a second count outside the core could disagree with the core's verdict, and the
  rule that verdict code lives in the core would break.

### Wait with the command until the core gives everything

No command until the core's result has every field.

* Bad, because nobody could check a video in the meantime, though the verdicts are complete.
