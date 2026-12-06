# Proposal

## Why

The real-footage check analyses whole files: the whole of Tears of Steel took 595 s for 2.5 s of
flashing, and every change to the analysis records those results again
([issue 40](https://github.com/martinfrancois/seizurecheck/issues/40)). A user with a long file has
the same problem. Cutting files would need an encoder and derived files; a time range in the
command checks the original file, whose fingerprint stays the same.

## What Changes

- The command takes `--from TIME` and `--to TIME`, in seconds such as `90.5` or in minutes and
  seconds such as `1:30.5`, and checks only the frames between them. The analysis reads margins
  around the range that the rule sets set, skips the frames before the margin and stops decoding
  after it.
- A failure is reported only on the frames of the range, so the verdict covers the range only.
  The result is that of a video holding only the frames read, so a check of the whole file can
  give another result in the range. The summary starts by saying so, the HTML report says it near its top and in its facts, and the
  JSON report holds the range and its margins.
- **BREAKING** for readers of the JSON report: schema version 2.0. `time_range` is new, and
  `video.duration` is null when decoding stopped after the range.
- A range that is empty, reversed, or starts or ends after the end of the file gets no verdict
  and exit code 2.
- `seizurecheck-core` gains `TimeRange`, `Margins::for_rule_sets` and `Analyzer::offer`.
- `cargo xtask real-footage` checks the time ranges the list names for each long file, checks
  several files side by side with `--jobs`, and checks every file whole with `--whole-file`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: the options `--from` and `--to`, the summary's first line for a range, and the
  cases of a range without a verdict.
- `report`: schema version 2.0 with the time range and an optional duration, and the HTML wording
  for a range.

## Impact

- `crates/seizurecheck-core`: a new module `time_range` and the gate in `analysis.rs`. No verdict of
  a whole-file analysis changes.
- `crates/seizurecheck-cli`: a new module `time_range` and the decoding loop in `run.rs`.
- `crates/seizurecheck-report`: the model, schema, template and example files.
- `xtask` and `docs/reference-set/`: time ranges, `--jobs` and `--whole-file`, and the results
  recorded again.
- `docs/reading-the-output.md`, `README.md` and `CONTEXT.md`.
