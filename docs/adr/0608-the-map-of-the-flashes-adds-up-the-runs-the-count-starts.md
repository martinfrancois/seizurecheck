---
status: accepted
date: 2026-12-26
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The map of the flashes adds up the runs the count starts

## Context and Problem Statement

The map of [ADR 0591](0591-a-map-adds-up-the-counted-transitions-of-each-part-of-the-picture.md) adds up
the runs that start in each part of the picture. To know which transitions start a run, it kept the
last transition of each pixel and its direction itself, because the rings of the count forget the
oldest runs and the batches write them in several forms.
[ADR 0642](0642-bound-feature-film-memory-with-disk-spilled-stills-bitsliced-maps-and-allocator-tuning.md)
made that copy small. It still answers a question a second time that the count for the flash limits has
answered already, for each changed pixel of each frame
([issue 1075](https://github.com/martinfrancois/seizurecheck/issues/1075)).

Where does the map get the runs from?

## Decision Drivers

* The map must agree with the count that gives the verdict.
* The report shows the same map for every way a frame is analysed.
* A map costs little next to the count.

## Considered Options

* The map reads which runs started from the count after each frame
* Each kernel that records transitions returns the runs it started
* The map keeps its own runs

## Decision Outcome

Chosen option: "The map reads which runs started from the count after each frame", because the count
names them in every form it keeps, and one short reader covers all of them.

A run starts at a frame exactly where the newest run of the pixel has that frame's number:

- The bit slices of a batch have a mask of the pixels that start a run, for each frame and block of 64
  pixels, and a mark for each block that has one.
- The packed and the unpacked rings date the newest run of each pixel, and the newest one of each block.
  So a block without a new run costs one comparison. The pixels of a uniform block share the runs of the
  first.
- A count that merges fast flashes dates the new run too and drops the earlier one. So the merged
  flashes stay on the map one by one, as ADR 0591 wants it.
- A twin count has runs of its own only in the blocks that left its parent. The others are read from the
  parent, also for a frame counted on its own. There the runs that the twin itself holds for those blocks can
  be out of date.

The rings do forget the oldest runs, but the map asks only for the newest, and right after the frame that
started it. So the reason of ADR 0591 for a copy doesn't hold.

This narrows ADR 0591, whose map no longer keeps the last transitions of each block, and the part of ADR
0642 about the bit-sliced maps, which are gone.
[ADR 0576](0576-an-estimate-falls-when-a-change-removes-the-memory-it-was-measured-for.md) lets an
estimate of the memory fall when a change removes memory and the estimate gets at least 5% lower. Here it
would get 1% to 3% lower without the 5 bytes per pixel for a rule set and the 20 for all six, and 5% lower
only for the Trace proposal alone in typical video. So the figures stay until the peaks are measured
again.

### Consequences

* Good, because the map can't differ from the count.
* Good, because a frame that leaves a batch needs nothing special for the map.
* Good, because the map has no memory for each pixel, 1.25 bytes before for each map and 4 above 254
  frames per second.
* Bad, because the map has to be taken before the count records another frame, unless the count is in bit
  slices.
* Bad, because the map of a twin counted one frame at a time has to wait until its parent has counted the
  frame too.

### Confirmation

- `flash/map/tests.rs` compares the map with a count pixel by pixel: for packed and unpacked rings, bit
  slices, merging, windows of 25, 60 and 300 frames, a frame that leaves a batch, and a twin that leaves
  its parent, in batches and one frame at a time.
- `crates/seizurecheck-core/tests/agreement` compares the results of every way of analysing a video, maps
  included.

## Pros and Cons of the Options

### The map reads which runs started from the count after each frame

One reader for each form of the runs names the pixels that started one, right after the count took the frame.

* Good, because the kernels that record transitions stay as they are.
* Bad, because a block with a new run is read once more.

### Each kernel that records transitions returns the runs it started

The code that writes the runs of a block hands back a mask of the pixels that started one.

* Good, because nothing is read again.
* Bad, because there are about ten such kernels, and each would write a mask that only a run with a report
  needs.

### The map keeps its own runs

The map remembers the last transition of each pixel, as before.

* Good, because the map doesn't depend on how the count stores its runs.
* Bad, because every changed pixel is worked out twice.

## More Information

What a map can cost at most was measured on 26 December 2026 with a build that leaves the maps out, on
two passages of a feature film at 1080p and 25 frames per second: all six rule sets, 24 threads, a JSON
and an HTML report, 12 processors kept free of other work, four pairs of runs. Without the maps, the
median processor time was 4.6% lower on the first passage (3.8% to 5.2%) and 4.3% lower on the second
(3.3% to 4.9%).
