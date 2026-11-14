---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under the owner's standing instruction to have the pull requests reviewed and merged"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Work on a frame runs in bands of 16 rows

## Context and Problem Statement

The analysis ran on one thread. A 1920 by 1080 frame under all six rule sets took 25 ms when
nothing changed and over 100 ms when every pixel flashed, so a minute of video at 30 frames per
second took between one and several minutes. The stages before counting work on each pixel on its
own: the conversion to R'G'B', photometry, and the detection of luminance and red transitions. They
can run on several threads at once. A verdict must not depend on the machine
([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md)), so every result
must be the same for every number of threads. How is the work on a frame split, and how are the
parts combined?

## Decision Drivers

* Every result is the same for every number of threads, by construction and not by chance.
* Enough parts to keep 8 to 24 threads busy at 1920 by 1080, without a part so small that handing
  it out costs more than the work.
* The area stage measures windows of rows and columns, so it can later work on the same parts once
  its structure is settled.
* No `unsafe` in `psecheck-core`.

## Considered Options

* Bands of 16 whole rows, from rayon's ordered parallel iterators
* One part per thread
* Columns or tiles

## Decision Outcome

Chosen option: "Bands of 16 whole rows, from rayon's ordered parallel iterators", because the
bands depend on the frame size alone, so the same pixels form the same bands on any machine, and
rayon hands the bands out and returns what each band found in band order without any `unsafe` in
psecheck.

* A band is 16 rows of the frame. The last band holds the rows left over, so a frame of 271 rows
  has 16 whole bands and one of 15.
* The work on a band reads the planes of the frame and earlier frames, and writes the band's own
  pixels and nothing else. Its result, such as whether any pixel of the band has a transition,
  comes back in band order, and the stage combines the results in that order. All combinations are
  integer or boolean.
* `crates/psecheck-core/src/bands.rs` is the one place that splits a plane into bands.

### Consequences

* Good, because a result can't depend on the number of threads or on which thread took which band.
* Good, because a 1920 by 1080 frame has 68 bands and a 3840 by 2160 frame 135, enough for any
  number of threads a desktop has.
* Bad, because rayon and the four crates it brings are new dependencies of the core.
* Neutral, because counting, the admission rules and the area stage still run on one thread. Their
  structure waits for the motion design of issue 37.

### Confirmation

`crates/psecheck-core/tests/flash/generated_digest.rs` has
`every_number_of_threads_gives_the_same_analysis`, which compares the whole analysis on 1, 2, 3
and 16 threads for every generated video it pins. `bands.rs` has unit tests for the band layout.

## Pros and Cons of the Options

### Bands of 16 whole rows, from rayon's ordered parallel iterators

`par_chunks_mut` over each plane, with the band's first pixel from its index.

* Good, because the work per band is a few thousand pixels or more, far above what handing out a
  part costs.
* Good, because whole rows are what the area stage and a later pattern scan need.
* Bad, because a stage that reads several planes of the same frame passes over the frame once per
  plane.

### One part per thread

The frame split into as many parts as there are threads.

* Good, because each thread gets one part and no more.
* Bad, because the parts would depend on the number of threads, so any result that a part boundary
  can reach would have to be shown not to depend on it.
* Bad, because one slow thread holds back the whole frame.

### Columns or tiles

Parts of the frame narrower than its width.

* Good, because a window of the area stage could fit in one tile.
* Bad, because a plane is stored row by row, so a column part is not one slice of memory and needs
  either copies or `unsafe` code to write to.

## More Information

[docs/performance.md](../performance.md) holds the measurements on 1, 8 and 24 threads.
