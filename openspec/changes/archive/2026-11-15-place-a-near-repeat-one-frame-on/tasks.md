# Tasks

## 1. Tests first

- [x] 1.1 Decoder unit tests at the edges: a repeated time with a decoding time one tick after
      and one tick short of one frame after the frame before, the decoding time of the frame
      before and one tick before it, a step back with such a decoding time, also of one tick and
      onto the grid point of the frame before, a repeat of a time the frame before does not carry
      itself, the frame after the near repeat one tick either side of two frames and without a
      timestamp, and the shape at 30,000/1,001 frames per second in ticks of 1/90,000 s and of
      1/1,000 s and at 25 frames per second in ticks of 1/12,800 s
- [x] 1.2 `times-near-repeat-before-a-key-frame.mp4` decodes with its frames placed, and its
      digest replaces `refused`
- [x] 1.3 A fixture whose failure rests on the frame players show for one tick, and a command
      test that its flash is counted and the placed frames are listed

## 2. Implementation

- [x] 2.1 The rule in `Clock::fits`
- [x] 2.2 The sentence of the interpretation in the command

## 3. Records

- [x] 3.1 ADR 0171, ADR 0169 superseded, `CONTEXT.md`, `docs/reading-the-output.md`, the
      fixtures' README
- [x] 3.2 `ci/run`

## Workflow follow-up

Archive the change in the same pull request with `openspec archive place-a-near-repeat-one-frame-on --yes`.
