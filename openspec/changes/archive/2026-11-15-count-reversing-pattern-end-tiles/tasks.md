# Tasks

## 1. Tests first

- [x] 1.1 The two reversing patterns of issue 92 fail under the four rule sets
- [x] 1.2 Reversing patterns of 25.009% fail off the tile edges in all four orientations
- [x] 1.3 A reversing pattern fails wherever its first tile column starts across a tile
- [x] 1.4 Oscillating upright and level patterns of 25.009% fail off the tile edges, and
      oscillating patterns in all four orientations on them; those at or under 25% pass
- [x] 1.5 A drift whose end tiles hold 2 lines of its stripes flows, both ways, in all four
      orientations
- [x] 1.6 Unit tests of a flip that keeps both ends, of a flowing tile judged with the tile
      ahead, and of the scan step

## 2. Implementation

- [x] 2.1 A flip that keeps both ends of its stripe is deep, in `motion::flip`
- [x] 2.2 A flowing tile is judged with the tile ahead of it, in `MotionWindow::classes`
- [x] 2.3 Analysis versions and the pinned digests and real-footage results

## 3. Records

- [x] 3.1 ADRs 0176 and 0177, `docs/architecture/pattern-model.md`
