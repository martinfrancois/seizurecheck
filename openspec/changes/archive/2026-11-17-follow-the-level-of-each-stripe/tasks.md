# Tasks

## 1. Tests first

- [x] 1.1 A unit test of the steps of one stripe's level: a step back within the window, two steps
      too far apart, a stripe that another replaces, a change under the critical difference
- [x] 1.2 The issue's stripes are changing in whole; stripes in opposite phase and stripes that
      pulse while they drift are changing in all of their columns, and dark stripes that pulse
      fail; the fade, the cut, the drift of two levels, one step and the slow drifts of narrow
      stripes pass
- [x] 1.3 A step back one frame within 0.5 s fails and one 0.5 s later passes, at every frame
      rate of the tests and at variable frame times

## 2. Implementation

- [x] 2.1 `level.rs`, `follow` and the pulse share in `motion.rs`, the luminance and the critical
      difference from `detector.rs`
- [x] 2.2 Analysis versions and the pinned digests and real-footage results

## 3. Records

- [x] 3.1 ADR 0226, the note in ADR 0167, `docs/architecture/pattern-model.md` and
      `docs/what-a-pass-does-not-cover.md`
