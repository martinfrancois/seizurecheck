# Proposal

## Why

A program that stores or checks JSON reports needs the schema that belongs to each report. It is
only in the source ([issue 939](https://github.com/martinfrancois/seizurecheck/issues/939)).

## What Changes

- Each release has `report.schema.json`, listed in `checksums.txt` and covered by the attestation.
- The pages on the output and on automatic pipelines give its address.
- No verdict and no report changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `release-archive`: a release has the schema of its JSON report.

## Impact

`.github/workflows/release.yml`, `docs/releasing.md`, `docs/reading-the-output.md` and
`docs/automatic-pipeline.md`.
