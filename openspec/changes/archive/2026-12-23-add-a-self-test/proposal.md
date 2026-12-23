# Proposal

## Why

[Issue 597](https://github.com/martinfrancois/seizurecheck/issues/597): somebody who installs
seizurecheck can't see whether their copy gives the verdicts the project measured. The reference
videos are rendered by the test suite only, so they would have to build from source and run the
tests.

## What Changes

- `seizurecheck --self-test` checks 26 short reference clips built into the program, each under the
  rule sets its source gives a verdict for, and prints how many of the 72 cases gave the expected
  verdict. It lists any case that did not.
- It exits with 0 when all match, with 1 when one does not, and with 3 when it could not finish.
- The smoke test of a release runs it on each archive, and `NOTICE` carries the licence of the Trace
  Center's test media, from which most clips are made.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: a self-test on request.
- `release-archive`: the licence of the clips, and the self-test of each archive.

## Impact

`crates/seizurecheck-cli` (a new module and the clips), `xtask` (the smoke test), the README, the
guide and the notices. No verdict, report or other option changes.
