## Why

Exit code 2 covers a damaged file as well as a wrong option, a missing file and too little memory.
A quality control system that sorts files by the code has to send the first back to the supplier
and try the others again, and can only tell them apart by the English text on standard error
([issue 410](https://github.com/martinfrancois/seizurecheck/issues/410)).

## What Changes

- **BREAKING**: exit code 2 means that the file is refused. Every other run without a verdict exits
  with 3.
- Before a file is refused its bytes are read again. When they changed, the run exits with 3, so a
  file that is still being copied is not taken for a damaged one.
- After 2 or 3, standard output never holds a complete report.
- `--help`, the README, `README.txt` and the guide list the four codes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: which exit code a run without a verdict gets.

## Impact

`crates/seizurecheck-cli/src/no_verdict.rs` and its callers, the errors of
`crates/seizurecheck-decode`, `cargo xtask footage`, the terms
"Refused file" and "Unfinished run" in `CONTEXT.md`, and ADR 0521, which narrows ADR 0027, ADR 0106
and ADR 0107.
