---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's standing instruction to have the pull requests reviewed and merged"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Work on a frame runs in bands of 16 rows

Narrowed by [ADR 0181](0181-sums-over-the-whole-frame-are-counted-on-the-bands-and-carried-down.md):
the integral images of admission and of the area stage's windows are counted on the bands and
carried down from band to band, so they no longer stay on one thread. Narrowed by
[ADR 0182](0182-the-pattern-detectors-per-pixel-steps-run-on-the-bands.md): the pattern
detector's per-pixel steps after its frame map run on the bands too. Narrowed by
[ADR 0315](0315-the-reading-of-bounded-flat-stripes-runs-on-the-bands.md): the reading of bounded
flat stripes runs on the bands too. Narrowed by
[ADR 0371](0371-whole-frame-steps-of-the-flash-analysis-run-on-the-bands.md): the copies and clears
of whole planes, the origins of the turning-point stages, the scene changes and the densest window
run on the bands too.

## Context and Problem Statement

The analysis ran on one thread. A 1920 by 1080 frame under all six rule sets took 25 ms when
nothing changed and over 100 ms when every pixel flashed, so a minute of video at 30 frames per
second took between one and several minutes. Most of the work is on each pixel on its own: the
conversion to R'G'B', photometry, the detection of luminance and red transitions, and the run rings
of counting, where the flash area is a sum of pixels and a rectangle around them. That work can
run on several threads at once. A verdict must not depend on the machine
([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md)), so every result
must be the same for every number of threads. How is the work on a frame split, and how are the
parts combined?

## Decision Drivers

* Every result is the same for every number of threads, by construction and not by chance.
* Enough parts to keep 8 to 24 threads busy at 1920 by 1080, without a part so small that handing
  it out costs more than the work.
* The admission rules and the windows of the area stage read whole-frame sums, so they can later
  work on the same parts, or build those sums once per frame between detection and counting.
* No `unsafe` in `seizurecheck-core`.

## Considered Options

* Bands of 16 whole rows, from rayon's ordered parallel iterators
* Bands of 16 whole rows on scoped threads of the standard library
* One part per thread
* Columns or tiles

## Decision Outcome

Chosen option: "Bands of 16 whole rows, from rayon's ordered parallel iterators", because the
bands depend on the frame size alone, so the same pixels form the same bands on any machine, and
rayon hands the bands out and returns what each band found in band order without any `unsafe` in
seizurecheck.

* A band is 16 rows of the frame. The last band holds the rows left over, so a frame of 271 rows
  has 16 whole bands and one of 15.
* The work on a band reads the planes of the frame and earlier frames, and writes the band's own
  pixels and nothing else, in planes or in run rings. Its result, such as whether any pixel of the
  band has a transition, how many pixels flash or the rectangle around them, comes back in band
  order, and the stage combines the results in that order. All combinations are integer or
  boolean.
* `crates/seizurecheck-core/src/bands.rs` is the one place that splits a plane into bands.

### Consequences

* Good, because a result can't depend on the number of threads or on which thread took which band.
* Good, because a 1920 by 1080 frame has 68 bands and a 3840 by 2160 frame 135, enough for any
  number of threads a desktop has.
* Bad, because rayon and the five crates it brings are new dependencies of the core.
* Neutral, because the admission rules, a scan of the area stage's windows, the scene changes and
  the pattern detector's steps after its frame map still run on one thread. The pattern scan and
  the frame map run on bands, see
  [ADR 0126](0126-the-pattern-scan-hands-out-16-lines-of-a-direction-at-a-time.md). A step that
  needs sums over the whole frame, such as the integral images of a window, either builds them
  once per frame between detection and counting, where the photometry history still holds the
  frame before, or stays on one thread.

### Confirmation

`crates/seizurecheck-core/tests/flash/generated_digest.rs` has
`every_number_of_threads_gives_the_same_analysis`, which compares the whole analysis on 1, 2, 3
and 16 threads for every generated video it pins. `bands.rs` has unit tests for the band layout.

## Pros and Cons of the Options

### Bands of 16 whole rows, from rayon's ordered parallel iterators

One job per band, with the band's slices of each plane it writes, handed to rayon's ordered
`into_par_iter`; the band's first pixel comes from its index.

* Good, because the work per band is a few thousand pixels or more, far above what handing out a
  part costs.
* Good, because whole rows are what the area stage and a later pattern scan need.
* Bad, because a stage that reads several planes of the same frame passes over the frame once per
  plane.

### Bands of 16 whole rows on scoped threads of the standard library

The same bands, with `std::thread::scope` starting threads for each step of each frame and a queue
of bands of seizurecheck's own.

* Good, because the core needs no new crate.
* Bad, because every step of every frame starts and joins its threads again, or seizurecheck keeps a
  pool of threads and a queue of its own, which is the part of rayon this would rewrite.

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
