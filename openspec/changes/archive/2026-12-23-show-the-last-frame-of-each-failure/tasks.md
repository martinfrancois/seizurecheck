# Tasks

## 1. Tests first

- [x] 1.1 `crates/seizurecheck-cli/tests/reports.rs`: a failure longer than a second shows its
      first and its last frame, the last at the failure's end time; the field failure's last
      still names its last sample; the still counts of the other tests; the marked picture and the
      reasons
- [x] 1.2 `crates/seizurecheck-report/tests/html.rs` and `tests/presentation.rs`: the captions,
      the source of a field failure's last still, the marked picture and the reasons
- [x] 1.3 `crates/seizurecheck-cli/src/run.rs`: which frames a failure shows
- [x] 1.4 `crates/seizurecheck-core/src/analysis/parallel.rs`: the analysis hands out the last frame
      of each flash failure
- [x] 1.5 `crates/seizurecheck-core/tests/flash/marking.rs`: the pixels marked under every rule set

## 2. Implementation

- [x] 2.1 `frames_shown` and `wanted_stills` in the CLI
- [x] 2.2 The caption and the source check in the report crate, and the doc comment of
      `PresentationFailure::still` with the generated schema
- [x] 2.3 The last frame of a flash failure kept during the analysis
- [x] 2.4 `Marker` in the core, `seek_replay_from` in the decoder, `marks.rs` in the CLI and in the
      report crate

## 3. Records

- [x] 3.1 ADR 0454 and ADR 0511, notes in ADR 0107, 0108 and 0393, `docs/README.md`, `CONTEXT.md`,
      `README.md`, `docs/reading-the-output.md`
- [x] 3.2 The measured work on a file with many failures in ADR 0454, ADR 0511 and
      `docs/performance.md`
