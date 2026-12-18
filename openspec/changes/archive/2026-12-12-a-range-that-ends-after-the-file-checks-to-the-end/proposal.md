## Why

A `--to` after the end of the file gives no verdict, and only after the whole file was decoded
and analysed ([issue 582](https://github.com/martinfrancois/seizurecheck/issues/582)). A script
that checks a film in parts must learn the length first to write the last `--to`, and a round
`--to` on a shorter clip gets no verdict, though every frame the user asked for that exists can be
checked. FFmpeg reads to the end for `-to` past the end and succeeds.

## What Changes

- A `--to` after the end of the file checks to the end of the file and gives the verdict of that
  range, exit code 0 or 1, instead of no verdict and exit code 2.
- The JSON report's `time_range.to` is the end of the file, as for a range without `--to`, and
  the summary and the HTML report say that the range ends where the file ends.
- A `--from` at or after the end of the file still gives no verdict, exit code 2.
- The refusal of a time that can't be read names all three forms the help gives, including
  hours, minutes and seconds.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: a range that ends after the file checks to the end, and only a range that
  starts after it gives no verdict.

## Impact

- `crates/seizurecheck-cli`: `time_range.rs` (the refusal, the stated range, the message), `run.rs`
  (the check after decoding), the help of `--to`, and `tests/time_range.rs`.
- `crates/seizurecheck-report`: the stated range carries whether it ends at the file end, and the
  HTML words say so. The JSON report and its schema are unchanged.
- `docs/reading-the-output.md` and ADR 0154, narrowed by the new ADR 0409.
