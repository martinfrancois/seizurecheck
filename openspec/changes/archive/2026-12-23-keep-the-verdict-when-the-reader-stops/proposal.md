## Why

`seizurecheck video.mp4 | head -n 4` can print "cannot write to standard output: Broken pipe",
exit with 2 and remove the reports it had written, although the check finished. Whether it does
depends on the size of the pipe
([issue 569](https://github.com/martinfrancois/seizurecheck/issues/569)). A pager that is quit
does the same.

## What Changes

- When the program that reads standard output stops early, the run prints no message, keeps the
  reports and gives the exit code of the verdict. `--help` and `--version` exit with 0.
- Every other failure to write standard output, such as a full disk, still ends without a verdict.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: a requirement for a reader that stops early, and the two requirements that said
  every failed write to standard output takes the verdict away.

## Impact

`print` and `write_everything` in `crates/seizurecheck-cli/src/run.rs`, ADR 0520, which narrows
ADR 0107 and ADR 0418, and `docs/reading-the-output.md`.
