---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The JSON report is a versioned contract with a schema generated from its types

Narrowed by [ADR 0329](0329-the-version-numbers-restart-at-the-first-release.md): `schema_version`
is 1.0 at the first release and goes up from there. Until that release it stays 1.0, and a change
to the report updates the schema only. A number that a record written before the restart names
counts no released version.

Narrowed by [ADR 0631](0631-the-report-says-one-thing-in-one-way.md): no field is optional any more.
Each is always in the report, null or an empty list where it has nothing to give, so an addition is a
new field that is always there. The meaning of an identifier counts as part of the contract, and the
wording of a text for people does not.

Narrowed by [ADR 0730](0730-from-1-0-0-on-a-fix-is-breaking-only-if-it-changes-the-reports-contract.md):
from 1.0.0 on, whatever raises the major number here also raises the major version of seizurecheck. An identifier of an
interpretation, an evidence note or an entry in `not_covered` that stops appearing because what it names is gone raises
neither. A fixed value that nothing writes any more stays in the schema until the major number goes up. Correcting a
wrong description raises nothing either, when the value was the intended one and doesn't change.

## Context and Problem Statement

[ADR 0027](0027-command-defaults-exit-codes-and-report.md) fixed what the JSON report holds. CI
jobs and scripts will read it, for example to fail a build on one rule set or to archive verdicts
by fingerprint. A field that moves or changes meaning breaks those readers without a sound. How
does seizurecheck describe the JSON's shape, keep the description true, and tell readers when the
shape changes in a way that breaks them?

## Decision Drivers

* The description must not drift from what the code writes.
* A reader must see from the document alone which shape it has.
* A reader written for one version should keep working when seizurecheck only adds to the report.
* The project's dependency rules: established crates only, releases at least seven days old, one
  version of each crate, licences from the list in `deny.toml`.

## Considered Options

* A JSON Schema generated from the Rust types and checked in
* A JSON Schema written by hand, with tests that validate reports against it
* No schema, only prose documentation of the fields

## Decision Outcome

Chosen option: "A JSON Schema generated from the Rust types and checked in", because the types
are the only place the shape is defined, so the schema can't drift from the output, and the
checked-in file shows every change to the contract in review.

How it works:

- `schemars` 1.2.3 derives the schema from the report's types, with the types' doc comments as
  descriptions. `seizurecheck_report::json_schema()` returns it, and
  `crates/seizurecheck-report/schema/report.schema.json` holds it.
- The test `checked_in_schema_matches_the_types` fails when the file and the types differ, and
  prints the command that rewrites the file.
- Every report starts with `schema_version`, `MAJOR.MINOR`, starting at `1.0`. The schema states
  the version as a constant, so a report and its schema can't disagree.
- Breaking change, which raises the major number and resets the minor: removing or renaming a
  field, changing a field's type, unit or meaning, removing an enumeration value, making an
  optional field required, or narrowing what a field may hold.
- Addition, which raises the minor number: a new optional field or a new enumeration value.
  Readers must ignore fields they don't know and handle enumeration values they don't know, and
  the schema allows unknown fields for that reason. The schema lists the allowed enumeration
  values, so a program that validates a report checks it against the schema of the report's own
  `schema_version`, not an older one.
- A change to a description that keeps the meaning raises nothing.

### Consequences

* Good, because the schema and the output come from the same types.
* Good, because a reader can check the version before reading anything else.
* Bad, because a doc comment edit changes the schema file, so a pure wording change also needs
  the file rewritten.
* Bad, because reports are checked against the schema by a test helper that understands only the
  keywords the generated schema uses, not by a full validator; see the last option below.

### Confirmation

`cargo test -p seizurecheck-report --test schema`: `checked_in_schema_matches_the_types`,
`schema_version_in_the_schema_is_the_one_reports_carry`, `reports_are_valid_against_the_schema`
and `the_schema_check_finds_a_wrong_report`. `SCHEMA_VERSION` in
`crates/seizurecheck-report/src/model.rs` points at this record.

## Pros and Cons of the Options

### A JSON Schema generated from the Rust types and checked in

`schemars` reads the types and their serde attributes and writes a JSON Schema (draft 2020-12).
The file is committed, and a test compares it with a fresh generation. `schemars` 1.2.3 adds 6
crates to `Cargo.lock`, each released at least seven days before, under MIT or Apache-2.0, and no
second version of any crate.

* Good, because there is one place to change.
* Good, because serde attributes such as renamed enumeration values reach the schema without a
  second edit.
* Bad, because three types serialise by hand (the schema version, the digest and finite numbers)
  and need a hand-written schema, which the validity test covers.

### A JSON Schema written by hand, with tests that validate reports against it

The schema file is the source, and the tests check every report the tests build against it with
a validator crate.

* Good, because the schema can say more than derived types do, such as cross-field rules.
* Bad, because the shape lives in two places that must change together.
* Bad, because the established validator, `jsonschema` 0.60.2, brings 64 crates into
  `Cargo.lock` (checked on 2026-11-13), among them a second major version of `syn` (2.0.119 next
  to 3.0.9), a crate under MIT-0, which `deny.toml` does not list, and `bumpalo` 3.20.4,
  released the same day. `boon`, a smaller validator, had no release in the last 12 months.

### No schema, only prose documentation of the fields

A page in the docs lists the fields.

* Good, because it costs nothing to set up.
* Bad, because nothing checks that the page matches the output, and readers can't validate a
  report.

## More Information

The report's input model and its rules are in
[ADR 0061](0061-report-crate-has-its-own-input-model.md). If a validator crate meets the
dependency rules later, `reports_are_valid_against_the_schema` can switch to it and the helper in
`crates/seizurecheck-report/tests/schema.rs` can go.
