## Why

The analysis holds several hundred bytes per pixel of the frame for as long as it runs, and
nothing compared that with the memory of the machine. An ordinary 4K clip needs about 7 GB under
all six rule sets, so on a machine with 8 GB the run ended in an aborted allocation or the
system's kill: no verdict, no exit code 2 and no message that said why
([issue 427](https://github.com/martinfrancois/seizurecheck/issues/427)).

## What Changes

- Before the analysis starts, the command estimates the memory it will hold from the picture size
  and the selected rule sets, and compares it with what the process can get: the system's
  available memory, or less where a control group of the process limits it.
- When the estimate is larger, the run ends with exit code 2 and a message that names the picture
  size, the memory needed, the memory there is, and what the user can do.
- When the estimate fits but a second estimate, from video that flashes over the whole frame,
  does not, the analysis starts and standard error warns that the system may end it with no
  verdict and no message.
- The new option `--memory-mb` sets the memory the analysis may take, in place of what the system
  says, for a service that runs the command under a limit of its own.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: a new case of no verdict, before the analysis starts, and the option
  `--memory-mb`.

## Impact

`crates/seizurecheck-cli/src/memory.rs`, `arguments.rs` and `run.rs`; the `sysinfo` crate and its
dependencies in `Cargo.lock`, `deny.toml` and `release/THIRD-PARTY.txt`; ADR 0337; the memory
figures in `README.md`, `docs/reading-the-output.md` and `docs/reference-set/real-footage.md`;
the memory the real footage of the complete check plans with, in `xtask/src/footage.rs`, ADR 0316
and `docs/agents/local-ci.md`. No verdict and no report changes.
