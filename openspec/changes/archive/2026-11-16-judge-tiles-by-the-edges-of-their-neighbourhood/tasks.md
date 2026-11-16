# Tasks

## 1. Tests first

- [x] 1.1 A pattern that oscillates once a second over 25% fails in all four orientations, and
      upright stripes at every frame rate and at variable frame times; the same at 25% passes
- [x] 1.2 Stripes that change width in place, a pattern that zooms in and out, and a pattern
      whose halves move opposite ways fail over 25%
- [x] 1.3 Two moves of a pixel more than a window apart are a change of direction, and one move
      is not
- [x] 1.4 Stripes wider than the frame map reaches are changing when they oscillate, and
      stationary when they stay
- [x] 1.5 Still fine stripes with soft edges under noise never flow, and the still patterns
      under noise stay stationary
- [x] 1.6 Unit tests of the sign test, of a turn and how long it is read, of the way without a
      time limit, of a tile that forgets, of the tile's own edges, of edges that agree over the
      window, of a stripe without ends at 254 and 255 samples, and of each class rule at its
      share
- [x] 1.7 A turn is read for 0.5 s and a slow pan across slanted stripes flows, each at every
      frame rate and at variable frame times
- [x] 1.8 A pan across stripes halfway between the rows and a diagonal flows, and the edges of
      each scan direction count apart

## 2. Implementation

- [x] 2.1 Edge moves and readings per tile in `MotionWindow::push`, on the bands
- [x] 2.2 Agreement and turns per tile, and the class rule
- [x] 2.3 Analysis versions and the pinned digests and real-footage results

## 3. Records

- [x] 3.1 ADR 0167 and ADR 0180, the interpretation and the table of ADR 0165,
      `docs/architecture/pattern-model.md`
