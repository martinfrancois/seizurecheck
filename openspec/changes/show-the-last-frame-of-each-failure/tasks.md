# Tasks

## 1. Tests first

- [x] 1.1 `crates/seizurecheck-cli/tests/reports.rs`: a failure longer than a second shows its
      first and its last frame, the last at the failure's end time; the field failure's last
      still names its last sample; the still counts of the other tests
- [x] 1.2 `crates/seizurecheck-report/tests/html.rs` and `tests/presentation.rs`: the captions
      and the source of a field failure's last still
- [x] 1.3 `crates/seizurecheck-cli/src/run.rs`: which frames a failure shows

## 2. Implementation

- [x] 2.1 `frames_shown` and `wanted_stills` in the CLI
- [x] 2.2 The caption and the source check in the report crate, and the doc comment of
      `PresentationFailure::still` with the generated schema

## 3. Records

- [x] 3.1 ADR 0454, its note in ADR 0108, `docs/README.md`, `CONTEXT.md`, `README.md`,
      `docs/reading-the-output.md`
- [x] 3.2 The measured cost on a long file in ADR 0454 and `docs/performance.md`
