# Tasks

## 1. Tests first

- [x] 1.1 The coarse oscillating stripes of issue 102 over 25% fail under the four rule sets
- [x] 1.2 Stripes with a period of 20 and 120 pixels that move by 1 pixel, and by the least the
      detector sees, over 25% fail; those at or under 25% pass
- [x] 1.3 Every tile of an oscillating pattern over half of the frame is changing in all four
      orientations
- [x] 1.4 A still pattern under noise stays stationary, and the same pattern oscillating under
      noise fails
- [x] 1.5 Unit tests of a stripe move, of a stripe at the end of a pattern, of a tile whose
      stripes turn, of stripes that change width, and of a stripe move that never makes a tile
      flow
- [x] 1.6 Every tile of an oscillating pattern is changing at 640 x 360 too, and an oscillation
      by the least the detector sees fails over 25% at every frame rate and at variable frame
      times
- [x] 1.7 A drift that speeds up is never changing and still flows

## 2. Implementation

- [x] 2.1 Stripe moves per pixel in `MotionWindow::push`
- [x] 2.2 A tile whose stripes turn is changing, in `MotionWindow::class`
- [x] 2.3 Analysis versions and the pinned digests and real-footage results

## 3. Records

- [x] 3.1 ADR 0179, the interpretation and the table of ADR 0165,
      `docs/architecture/pattern-model.md`
- [x] 3.2 The interpretation of ADR 0175 in the code and the table of ADR 0165
