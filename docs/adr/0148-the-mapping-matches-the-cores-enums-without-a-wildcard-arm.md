---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The mapping matches the core's enums without a wildcard arm

## Context and Problem Statement

The command turns the core's result into the report's model in
`crates/seizurecheck-cli/src/mapping.rs`. The core marked every public enum `#[non_exhaustive]`, so
each match on one in the command needed a wildcard arm, which gave no verdict
([ADR 0110](0110-the-report-says-where-the-cores-result-is-incomplete.md)). A test compared the
variants the mapping knew with the core's source. A variant the core added then built, and failed
that test, or with the test skipped, gave exit code 2 at run time.

The mapping now matches many more enums: every limit, both warning kinds, both pattern kinds and
the four pattern warnings. How does a variant the core adds stay out of a report until it is
mapped?

## Decision Drivers

* No result of the analysis may be dropped or shown as something else.
* A gap should show as early as possible: at build time rather than in a test or a run.
* The core and the command are in one workspace and are released together.

## Considered Options

* Drop `#[non_exhaustive]` from the enums the mapping matches
* Keep `#[non_exhaustive]` and a wildcard arm that gives no verdict

## Decision Outcome

Chosen option: "Drop `#[non_exhaustive]` from the enums the mapping matches", because a new
variant then stops the build of the command until a match names it.

* The core's `Limit`, `WarningKind`, `PatternKind`, `PatternWarningKind`, `FlashKind`,
  `AreaTest`, `Region`, `Comparison`, `ViewingCondition` and `PhotometricModel` are not
  `#[non_exhaustive]`. A comment above each says why.
* The mapping names every variant of these enums and has no wildcard arm.
* The test that compares the variants with the core's source stays, and the test of the fields
  reads the core's source too, so a field the core adds to a mapped type fails it.
* The core's structs stay `#[non_exhaustive]`. The mapping reads their fields and builds none.

### Consequences

* Good, because a variant the core adds can't reach a run unmapped.
* Bad, because adding a variant to one of these enums is a breaking change of the library for
  any outside crate that matches on it. seizurecheck-core has no outside users yet.

### Confirmation

`every_variant_of_the_core_s_enums_the_mapping_matches_is_mapped` and
`every_field_of_the_core_s_result_is_mapped_or_left_out` in `crates/seizurecheck-cli/src/mapping.rs`.
No match on one of these enums in that file has a `_` arm.

## Pros and Cons of the Options

### Drop `#[non_exhaustive]` from the enums the mapping matches

The mapping's matches name every variant, and the compiler checks that they do.

* Good, because the compiler finds the gap.
* Bad, because the library's enums can't grow without a breaking change.

### Keep `#[non_exhaustive]` and a wildcard arm that gives no verdict

The mapping stays as it was, and the test of the variants finds a new one.

* Good, because the library's enums can grow without a breaking change.
* Bad, because a new variant builds and only a test or a run finds it.
