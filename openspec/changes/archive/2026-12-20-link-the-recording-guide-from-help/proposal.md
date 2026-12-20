## Why

A recording of a web page can lose flashes when it is made at too low a frame rate, and it gets
the BT.1886 light model when the recorder tags it as television video. The help links the guide
to reading the output, but nothing in the program leads to advice on recording a web page
([issue 411](https://github.com/martinfrancois/seizurecheck/issues/411)).

## What Changes

- Add `docs/recording-web-content.md`, a guide to recording what a web page draws.
- Print its URL near the end of `--help`, below the guide to reading the output, with the same
  Git reference.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: the help links the guide to recording what a web page draws.

## Impact

`--help` grows by three lines. Verdicts, reports and exit codes stay as they are.
