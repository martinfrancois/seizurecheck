# Tasks

## 1. Tests first

- [x] 1.1 HTML report: a relaxed-tier warning shows its area against the area limit without
      saying what fails
- [x] 1.2 HTML report: an extended-flashing warning shows the area near the limit
- [x] 1.3 Command: the warning line of a pass through the relaxed tier
- [x] 1.4 xtask: `dist` sets the variable the report reads, in the tag form of the release
      configuration

## 2. Implementation

- [x] 2.1 `area_against` and the warning's label in `view.rs`
- [x] 2.2 The record links read `SEIZURECHECK_RECORDS_AT`, with `main` when it is not set
- [x] 2.3 `dist` sets `SEIZURECHECK_RECORDS_AT` to `v<version>`

## 3. Records and docs

- [x] 3.1 ADR 0161 and the docs index
- [x] 3.2 The checked-in example report
