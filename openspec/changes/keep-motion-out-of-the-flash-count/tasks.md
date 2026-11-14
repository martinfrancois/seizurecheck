# Tasks

## 1. Tests first

- [x] 1.1 Unit tests of the motion test and the join on single boxes: both sides of the balance
      limit, the dense share and the share of the join, clipped boxes, the direction a pixel
      moved, and still pixels around a sharp flash
- [x] 1.2 Scenes of 480 by 270 pixels under the six rule sets: a pan across squares and across
      stripes at several speeds, a text crawl, a disc that crosses, camera shake, the same pan
      with a flash of the whole frame, a flashing area that moves, stripes that flicker while
      they drift, patterns that reverse in place, new noise in fine and in coarse squares, red
      transitions, and a frame narrower than the box
- [x] 1.3 A flash with weak parts on both sides of the share of the join, and the two
      interpretations in the results
- [x] 1.4 A scene change under the NHK/JBA guideline that needs the transitions of balanced
      motion to reach 80% of the frame
- [x] 1.5 See each test that claims a change fail without the motion test and the join

## 2. The two steps

- [x] 2.1 Add `MotionTest`, `PatchJoin` and `BoxShare` with their constants, and give every
      rule set its motion test and, where it applies, its join
- [x] 2.2 Add `flash::motion` with `MotionFilter` and `PatchFilter`, and `Cover::mark_two`
- [x] 2.3 Run the motion test per detection stage and the join per stage and join, and count
      from the plane of each rule set
- [x] 2.4 Add the two interpretations and their conditions
- [x] 2.5 Raise the analysis version of every rule set

## 3. Pinned results

- [x] 3.1 Change the expectation of the noise test of single pixels to a pass under ITU-R
      BT.1702-3, with the texts that say so
- [x] 3.2 Pin the new digests of the results on Trace's videos and on generated content, after
      checking that only the lists of interpretations changed on Trace's videos
- [x] 3.3 Record the real footage again and remove the findings that no longer apply

## 4. Measurement and records

- [x] 4.1 Measure time per frame and peak memory against `main`
- [x] 4.2 Update the analysis model, the real-footage page and the crate documentation
