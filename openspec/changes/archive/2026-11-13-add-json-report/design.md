# Design

## Context

`seizurecheck-core` has no analysis types yet. `docs/architecture/analysis-model.md`, section "Shape
of the core", says what its `Analysis` result will hold per rule set. The HTML report comes in a
later change and must show the same facts as the JSON.

## Goals / Non-Goals

**Goals:**

- A crate that the command line can feed from the core's result once both exist.
- A JSON contract that a script can rely on across releases.

**Non-Goals:**

- The HTML report, still frames and charts.
- Writing the report from the command line, and its options.
- Computing the fingerprint. The caller reads the file and passes the digest.

## Decisions

- **The crate has its own input model** with public fields, built by `Report::new`, which checks
  the rules the spec lists. Considered: depending on `seizurecheck-core` (blocks on the core and ties
  the JSON to its internals) and an unchecked model (a mapping mistake writes a misleading
  report). Recorded in `docs/adr/0061-report-crate-has-its-own-input-model.md`.
- **The schema is generated from the types with `schemars`** and checked in at
  `crates/seizurecheck-report/schema/report.schema.json`. A test compares the file with a fresh
  generation; setting `SEIZURECHECK_WRITE_SCHEMA=1` while running it rewrites the file. Considered:
  a hand-written schema with a validator crate (two places to change, and `jsonschema` 0.60.2
  fails the dependency rules) and prose only (nothing checks it). Recorded with the versioning
  rule in `docs/adr/0060-json-report-is-a-versioned-contract-with-a-generated-schema.md`.
- **Reports are checked against the schema by a test helper** that knows the keywords the
  generated schema uses and fails on any other, so a new keyword can't slip through unchecked.
- **Fixed bytes.** Struct field order is the key order, no map with a varying order is used, the
  schema version is a constant, and numbers go through `serde_json`'s shortest round-trip form.
  A whole number is written without a fraction, so a count reads `8`, not `8.0`.
- **Times are exact fractions with seconds beside them**, and shares are computed from pixel
  counts inside the crate, so the share and the counts can't disagree.
- **The transition count over time is a list of stretches** of a constant count above zero, to
  keep the JSON small for long videos.
- **The input file is named, never located.** A name with `/` or `\` is refused, on every
  platform.

## Risks / Trade-offs

- [The core's result may carry something the model lacks] → the mapping change adds it as an
  optional field and raises the schema's minor version.
- [The schema test helper is not a full validator] → it panics on any keyword it does not know,
  and a test shows it finding each kind of error the schema can describe.
- [A doc comment edit changes the published schema] → the failing test prints the command that
  rewrites the file, and review sees the change.
