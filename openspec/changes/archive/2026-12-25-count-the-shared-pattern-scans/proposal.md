# Proposal

## Why

[Issue 983](https://github.com/martinfrancois/seizurecheck/issues/983): the real footage check of a
release never reaches the pattern scan that answers for two rule sets at once. The results are the
same with and without it, so nothing shows that it didn't run.

## What Changes

- The command has an option that its help leaves out, `--count-shared-pattern-scans`. It says on
  standard error how far that scan got.
- The release check runs two clips with it and fails when the scan knew of no unchanged lines.
- A test checks a generated clip that takes the scan through all its steps.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: a new requirement for the counts.

## Impact

`pattern_async.rs` and `scan.rs` of `crates/seizurecheck-core`, `arguments.rs`, `run.rs` and
`command.rs` of `crates/seizurecheck-cli`, `cargo xtask real-footage`, the list of real footage and
`ci.yml`.
