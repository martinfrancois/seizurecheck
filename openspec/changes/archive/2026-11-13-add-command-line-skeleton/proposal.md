# Proposal

## Why

The repository has no code yet. Other agents and maintainers need a workspace that builds, a
`seizurecheck` binary that the checks can run, and one honest behaviour to specify, so that the
OpenSpec workflow, the decision records and local CI are proven on a real change before analysis
work starts.

## What Changes

- Add the `seizurecheck` command. `seizurecheck --version` prints the tool name and version.
- Until analysis exists, every other invocation exits with code 2 and says on standard error that
  analysis is not implemented yet. Code 2 is the code the tool will keep for "the file could not be
  analysed", so a script that calls this early build never reads its result as a pass.
- Add the `seizurecheck-core` library crate, empty apart from its documentation and the ban on
  `unsafe`.

## Capabilities

### New Capabilities

- `command-line`: what the `seizurecheck` command accepts, prints and returns as its exit code.

### Modified Capabilities

None.

## Impact

- New crates `crates/seizurecheck-core` and `crates/seizurecheck-cli`, and the workspace `Cargo.toml`.
- No dependency is added to either crate.
- Later changes extend `command-line` with the video argument, `--standard` and the verdict exit
  codes 0 and 1, and remove the "not implemented" requirement when analysis arrives.
