# Tasks

## 1. Tests first

- [x] 1.1 Clock unit tests: the frame after a placed repeat with a decoding time exactly one frame
      after the repeat's place, storing that place or an earlier time; one tick before and after
      that decoding time, the place itself, two frames on and none; a stored time one tick after
      the place; the frame after a placed step back; a third frame in a row; the frame after the
      second placed frame one tick either side of one frame, two frames on and without a
      timestamp; the shape at the start and twice in a row; the second placed frame as the last
      frame; the shape at 30,000/1,001 frames per second in ticks of 1/90,000 s and of 1/1,000 s
      and at 25 frames per second in ticks of 1/12,800 s
- [x] 1.2 Fixtures: the shape in the middle with B-frames around it, which pins the digest of the
      other `times-` files made from the same source; the shape at frames 0 and 9 of three key
      frames in a row; the shape cut at the early frame, which stays refused
- [x] 1.3 Decoder tests for the three fixtures and their digests

## 2. Implementation

- [x] 2.1 `Clock::stamp` remembers why the frame before was placed and places the frame after a
      placed repeat

## 3. Records

- [x] 3.1 ADR 0168, ADR 0171 superseded, `docs/README.md`, `docs/reading-the-output.md`, the
      fixtures' README
- [x] 3.2 `ci/run`

## Workflow follow-up

Archive the change in the same pull request with `openspec archive place-the-frame-after-a-placed-repeat --yes`.
