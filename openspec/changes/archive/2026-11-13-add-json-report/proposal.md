# Proposal

## Why

martinfrancois decided what the report contains in ADR 0027
(`docs/adr/0027-command-defaults-exit-codes-and-report.md`): one verdict per
rule set, each failure with its clause, time span, measurement against the limit and area, the
interpretations relied on, the viewing condition, the tool version and analysis versions, and a
SHA3-256 fingerprint of the input file. Scripts and CI jobs will read the JSON form of that
report, so its shape is a public contract and needs a published schema and a version before
anyone depends on it. The analysis core is still being written, and the report can be built and
tested against a model of its own in the meantime.

## What Changes

- Add the `seizurecheck-report` library crate with the report's input model: per rule set the
  verdict, provisional flag, analysis version, failures, warnings, interpretations and the
  transition count over time, plus the input file, the video, the viewing condition and the tool
  version.
- Write that model as a JSON document with a `schema_version` field. Equal input gives
  byte-identical output: no time of the run, no absolute path, a fixed key order.
- Check in a JSON Schema generated from the model, and a test that fails when the model and the
  checked-in schema differ.
- Refuse to write a report whose content contradicts itself, such as a fail without a failure.
- Record what counts as a breaking change to the schema.

The command line does not write the report yet. The change that connects the core to the command
maps the core's result onto this model.

## Capabilities

### New Capabilities

- `report`: what the report of an analysis contains and how its JSON form is versioned.

### Modified Capabilities

None.

## Impact

- New crate `crates/seizurecheck-report`, a new member of the workspace `Cargo.toml`.
- New dependency `schemars` and the crates it brings into `Cargo.lock`. `serde` and `serde_json`
  are already in the lock file.
- New file `crates/seizurecheck-report/schema/report.schema.json`, the published schema.
- The HTML report is a later change of the same capability.
