# Tasks

## 1. Tests first

- [x] 1.1 Decoder unit tests at the edges: a repeated time and a step back placed one frame on, a
      decoding time one tick either side of one frame later, the frame after a placed one one tick
      either side, two placed frames in a row, a gap, no stated frame rate, no decoding time, the
      finer grid of a millisecond time base, a placed last frame
- [x] 1.2 Fixtures for each shape made by `generate.sh`, with their digests, and decoder tests on
      them
- [x] 1.3 Command: the interpretation with its count and times, and exit code 2 for a step back
      with no other time
- [x] 1.4 A flash on the frame before an exact repeat fails the file, and a repeated time one
      tick before its decoding time stays refused

## 2. Implementation

- [x] 2.1 The rule in `Clock::stamp` and the two errors
- [x] 2.2 The count and times in `Notes`
- [x] 2.3 The interpretation in the command

## 3. Records

- [x] 3.1 ADR 0169, ADR 0077 superseded, `docs/reading-the-output.md`, the fixtures' README
