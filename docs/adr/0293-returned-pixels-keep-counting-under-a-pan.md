---
status: accepted
date: 2026-11-29
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Returned pixels keep counting under a pan

## Context and Problem Statement

A pattern pixel that leaves the frame map and comes back within half a second is a returned
pixel, which counts as a flash of the pattern
([ADR 0098](0098-a-pattern-counts-once-it-has-been-on-screen-for-half-a-second.md)), and a tile
in which half of the pattern pixels returned is changing
([ADR 0100](0100-pattern-motion-classes-from-polarity-flips.md)). A photographed
fence that slides one pixel per frame leaves returned pixels behind every board that is not
regular enough to hold six pairs of stripes. The pan of
[issue 52](https://github.com/martinfrancois/seizurecheck/issues/52) fails ITU-R BT.1702-3 with 10
changing failures, the largest with 8,402 pixels against a limit of 7,168. The issue measured
that 8,083 of those pixels lie in tiles that are changing by returned pixels alone. Attachment 1
to Annex 1 exempts a pattern that visibly flows smoothly in one direction.

Earlier tests on single pixels were not adopted. One cleared a control with fixed stripes under
a moving shadow, one cut its changing frames from 67 to 27, and one kept six of the pan's
failures (issue 52). The stage of
[ADR 0292](0292-turns-and-returns-do-not-count-where-the-stripes-are-shown-unchanged.md) measures
how far the edges of a tile's surroundings moved, which no earlier attempt had.
[The research page](../research/pan-returned-pixels.md) measured three readings on top of it. Does
seizurecheck adopt one?

## Decision Drivers

* Missing a pattern that flashes is the worse of the two mistakes.
* The pan with halved exposure, the fixed stripes under the moving shadow, the stationary finding
  after the pan stops and every luminance flash finding of issue 52 keep their results.
* A change of light that does not travel with the picture keeps its changing failures.
* A prediction is written before a measurement, and a reading is run on small clips before it is
  built for the repository.

## Considered Options

* Keep counting returned pixels
* Leave them out where the edges of the surroundings step one way
* The same, with the levels of each tile within a floor
* The same, with each pixel equal to the one it came from

## Decision Outcome

Chosen option: "Keep counting returned pixels", because the first reading loses changing failures
where light changes beside the pan, the second has no floor that clears the pan, and the third
loses them where light changes by less than 20 cd/m2 from one frame to the next, needs the
picture to move by whole pixels and was run on thirteen small clips only.

Changing failures under ITU-R, as their number and the largest area in pixels. The clips are 448
by 64 pixels, and the limit is more than 7,168.

| Clip | Today | One way | Levels per tile, floor 20 and 90 cd/m2 | Each pixel equal to the one it came from |
| --- | --- | --- | --- | --- |
| Pan | 10, 8,402 | none | 10, 8,402 and 2, 7,489 | none |
| Pan, blocks of 56 columns at half exposure in turn | 8, 9,801 | 3, 8,089 | 8, 9,801 and 8, 9,744 | 8, 9,801 |
| Pan, bands at 0.3 of the exposure that move against it | 13, 13,226 | 9, 11,146 | 13, 13,226 | 13, 13,226 |
| Pan, whole picture 16% dimmer and back at 7.5 Hz | 10, 8,907 | not run | not run | 2, 8,085 |

The pan with halved exposure (11, 10,157), the fixed stripes under the moving shadow (1, 8,962)
and the stationary finding after the stop (16,020) are the same in every run. The pan that stops
loses the changing failure of its moving part (8,082) under the first and the third reading and
with a floor of 90 cd/m2.

Deciding step of the four-step procedure
([ADR 0015](0015-four-step-procedure-for-interpretations.md)): step 1 gives no test for a pan with
returned pixels. Step 2 measured the readings. Step 3 asks for the strictest reading that gets
every video right, and no reading clears the pan and keeps the changing failures of every clip
with light that changes beside it. Step 4 keeps ADR 0098 and ADR 0100 as they are.

### Consequences

* Good, because seizurecheck passes nothing it fails today.
* Good, because a later attempt starts from a measurement that tells the pan from the moving
  shadow. Where 64 tiles around a tile hold edges of each kind, the median step of the edges per
  frame is -1.03 to -1.07 samples in the pan and at most 0.006 in the shadow control, with
  single tiles up to 0.29.
* Bad, because issue 52 stays open. A pan across an irregular fence keeps failing as a changing
  pattern, beside the pan across unequal boards and the turning patterns of
  [ADR 0117](0117-turning-patterns-and-pans-across-unequal-stripes-stay-partly-changing.md).
* Neutral, because no verdict, number, result digest or analysis version changes.

### Confirmation

* `cargo test -p seizurecheck-core --test pattern tile_edges::a_flashing_pattern_over_a_quarter_fails_wherever_it_lies_against_the_tiles`
  holds that a tile whose pattern pixels return is changing.
* `cargo test -p seizurecheck-core --test pattern motion::a_pan_across_a_fence_with_narrow_gaps_is_partly_changing`
  holds the drawn pan of ADR 0117, which fails by the side of its flips.
* The photographic clips are made outside the repository. The issue gives their recipe, and
  [the research page](../research/pan-returned-pixels.md) defines the added clips and each reading
  so that they can be measured again.

## Pros and Cons of the Options

### Keep counting returned pixels

A tile in which half of the pattern pixels returned is changing, as today, whether or not the
picture moves.

* Good, because every pinned result stays.
* Bad, because a steady pan across a photographed fence fails as a changing pattern.

### Leave them out where the edges of the surroundings step one way

The mean place of the edges over 9 by 9 tiles steps the same way, by an eighth of a sample to 4
samples, at each of at least 15 frames of the turn memory, and the difference between the light
and the dark pattern pixels of the surroundings stays within 20 cd/m2.

* Good, because the pan has no changing failure, and the pan with halved exposure, the held
  crops and the shadow control keep their reports.
* Bad, because light that changes in half of the surroundings and returns in the other half
  leaves the mean where it was: 5 of 8 and 4 of 13 changing failures go.

### The same, with the levels of each tile within a floor

The difference between the light and the dark pattern pixels also stays within a floor in the
tile and in each of its 8 neighbours.

* Good, because with 20 cd/m2 every clip with changing light keeps its report.
* Bad, because the pan keeps its 10 failures at 20 cd/m2 and 2 at 90, where the blocks begin to
  lose area. A photograph that slides through a tile changes its levels as much as light does.

### The same, with each pixel equal to the one it came from

Fewer than 1/16 of the pattern pixels of the tile and of each neighbour differ by 20 cd/m2 or
more from the pixel that the step, rounded to whole pixels, says they came from, at every frame
kept except the two oldest.

* Good, because the pan has no changing failure and ten of the thirteen clips keep their
  reports, among them every clip with light that changes except the one below.
* Bad, because a comparison from frame to frame does not see light that changes by less than 20
  cd/m2 from one frame to the next: with the whole picture 16% dimmer and back at 7.5 Hz, 8 of 10
  changing failures go.
* Bad, because a pan by a fraction of a pixel and compressed footage were not measured, and the
  comparison needs pixels that match.
* Bad, because the pattern tests, the encodes of
  [issue 205](https://github.com/martinfrancois/seizurecheck/issues/205) and the real footage were
  not run.

## More Information

[The research page](../research/pan-returned-pixels.md) has every clip, every number and what a
later attempt has to explain.
