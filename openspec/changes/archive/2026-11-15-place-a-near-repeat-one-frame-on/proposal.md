# Proposal

## Why

A frame whose stored time repeats the time of the frame before, and whose decoding time is less
than one frame after it, gets no verdict today: the decoder refuses it and the command exits
with code 2. FFmpeg decodes every frame of such a file, and the frame after it confirms where the
repeated frame belongs.

Issue:
[A repeated frame time whose decoding time is one tick later gets no verdict](https://github.com/martinfrancois/seizurecheck/issues/86).

## What Changes

- A frame whose stored time repeats the stored time of the frame before is placed one frame after
  the frame before when its decoding time is after the frame before and less than one frame after
  it, as it already is when its decoding time is exactly one frame after it.
- The frame after it must carry, as its own stored time, exactly two frames after the frame before,
  or the decoding ends, as after every placed frame.
- A time that steps back keeps the rule of ADR 0169: only a decoding time exactly one frame on
  places it. Every other time that does not rise still ends the decoding.
- The interpretation that lists the placed frames says that the decoder placed them one frame
  after the frame before by the decoding times, which holds for both shapes.
- No analysis version changes: every file this affects got no verdict before.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: the requirement on frame times that do not rise and the one that counts the placed
  frames.
- `command-line`: the scenario on frames placed by their decoding time.

## Impact

`crates/seizurecheck-decode/src/timing.rs`, the wording of the interpretation in
`crates/seizurecheck-cli/src/decoder.rs`, one new fixture and two digests, ADR 0171, which supersedes
ADR 0169, `CONTEXT.md` and `docs/reading-the-output.md`.
