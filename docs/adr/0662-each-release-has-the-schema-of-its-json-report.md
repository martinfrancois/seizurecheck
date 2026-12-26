---
status: accepted
date: 2026-12-26
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Each release has the schema of its JSON report

## Context and Problem Statement

[ADR 0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md) says to check a
report against the schema of its own `schema_version`. The schema states that version as a
constant, so the schema of another version refuses the report. Up to 0.7.0 the schema is only in
the source. Whoever stores reports has to find the file at the right tag, and nothing vouches for
it. Where does a program get the schema of a report it has?

## Decision Drivers

* A program that has only a report must find its schema from what the report says.
* The file must be checkable like the others of a release.
* Nothing new to keep running.

## Considered Options

* A file of each release
* An option that prints the schema
* An address for each `schema_version`

## Decision Outcome

Chosen option: "A file of each release", because `tool_version` in the report gives its address,
and `checksums.txt` and the attestation cover it like the other files.

### Consequences

* Good, because `releases/download/v<tool_version>/report.schema.json` needs no program and no
  lookup.
* Bad, because releases with the same `schema_version` each publish a file, and the descriptions in
  them can differ.
* Bad, because a program built from source between two releases names the release before it, whose
  schema can differ.
* Bad, because the releases up to 0.7.0 have no such file.

### Confirmation

`the_release_workflow_publishes_the_schema_of_the_json_report` in `xtask/src/release.rs` checks the
workflow and the docs. `checked_in_schema_matches_the_types` keeps the file equal to what the
program writes.

## Pros and Cons of the Options

### A file of each release

The release workflow copies the checked-in schema beside the archives before it writes the
checksums.

* Good, because it takes one line in the workflow and one in the attestation.
* Bad, because it needs access to GitHub, or a copy kept beside the reports.

### An option that prints the schema

`seizurecheck --json-schema` writes the schema that belongs to the program.

* Good, because it works without a network.
* Bad, because a service that only stores reports doesn't have the program of each version. It can
  still be added later.

### An address for each `schema_version`

The `$id` of the schema becomes the address of a website that has every version.

* Good, because all releases with the same `schema_version` share one address.
* Bad, because someone has to keep the website running.
