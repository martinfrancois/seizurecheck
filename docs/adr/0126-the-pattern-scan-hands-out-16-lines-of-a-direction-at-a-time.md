---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's standing instruction to have the pull requests reviewed and merged"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The pattern scan hands out 16 lines of a direction at a time

Narrowed by [ADR 0434](0434-the-frame-map-reaches-every-end-of-a-stripe-on-its-line.md): a sample of
the scan holds 8 bytes, so the plane of samples below takes 8 bytes per pixel, not 6.

## Context and Problem Statement

The pattern check scans each luminance frame along rows, columns and both diagonals, and builds a
map of the frame from the chains it found. On one thread it took most of the time of a frame: at
1920 by 1080 under all six rule sets, a still sRGB picture took 24.7 ms on `main` at 613346f and
108.8 ms at b139f7f, once the pattern check arrived, by `docs/performance.md`.
[ADR 0124](0124-work-on-a-frame-runs-in-bands-of-16-rows.md) splits the work on a frame into bands
of 16 rows, but only a scan along rows reads whole rows. A scan along a column or
a diagonal reads one pixel of every row it crosses, and writes one sample there. How does the scan
run on several threads with the same result on any number of them?

## Decision Drivers

* Every result is the same for every number of threads.
* The scan of one line reads only that line and writes only its own samples, so lines can be
  scanned in any order.
* No `unsafe` in `seizurecheck-core`, and no second way of splitting work besides `Bands`.
* No slower on one thread than the scan it replaces.

## Considered Options

* Rows in place, the other directions in groups of 16 lines through a staging plane
* Groups of 16 lines that return a list of the samples they kept
* Samples kept in the order of the lines, read there by the frame map
* Transpose the plane for columns, and shear it for the diagonals

## Decision Outcome

Chosen option: "Rows in place, the other directions in groups of 16 lines through a staging
plane", because each group writes a stretch of memory of its own, each band of rows then reads its
own pixels, and on one thread it took 90 to 102% of the time of the scan it replaces.

* The rows of a band are lines of the row direction, so each band scans its rows into its own
  samples.
* The lines of the other directions come in a fixed order, and `Bands::run` hands them out 16 at a
  time. Each group writes its lines end to end into its stretch of a staging plane. Then each band
  of rows reads the sample of each of its pixels from the line that pixel lies on.
* A line without an edge writes nothing and is marked, and its pixels read an empty sample. A
  direction without any edge leaves the staging plane unread.
* The map of the frame works on bands of rows, since each of its pixels reads the samples of its
  own pixel and of one neighbour. Its tile tests come back per band and are added in band order.

### Consequences

* Good, because the scan and the map run on the threads of `Bands`, with the same groups on any
  machine.
* Bad, because the analysis holds one more plane of samples, 6 bytes per pixel. The detectors
  scan one after the other and each direction is read back before the next is scanned, so they
  share it.
* Neutral, because the detector's steps after the map, such as following a pattern over time, still
  run on one thread.

### Confirmation

`crates/seizurecheck-core/tests/pattern/synthetic.rs` has
`every_number_of_threads_gives_the_same_analysis_of_patterns`, which compares the whole analysis
on 1, 2, 3 and 16 threads for tests of the synthetic set along every direction, with motion and on
part of the frame. A unit test in `scan.rs` checks that every pixel reads the sample its line
wrote.

## Pros and Cons of the Options

### Rows in place, the other directions in groups of 16 lines through a staging plane

Each band scans its own rows. The lines of the other directions go out 16 at a time, each group
writes them into its stretch of a staging plane, and each band of rows then copies the samples of
its pixels from there.

* Good, because each group and each band writes memory of its own, so it needs no `unsafe`.
* Good, because the frame map reads the samples in the order of the pixels, as before.
* Bad, because the samples of three directions are copied once more, from the staging plane.

### Groups of 16 lines that return a list of the samples they kept

Each group of 16 lines returns the samples it kept, each with the index of its pixel, and the
lists are written into the plane of samples in group order.

* Good, because nothing beyond the lists is held between frames.
* Bad, because measured on one thread the pattern check took 114 to 174% of the time of the scan
  it replaces: each kept sample went into a list with its pixel index, and on a patterned frame
  most samples are kept.

### Samples kept in the order of the lines, read there by the frame map

Each direction keeps its samples in the order of its lines, and the frame map finds the sample of
a pixel by the line it lies on and its place on that line.

* Good, because no sample is copied and no staging plane is held.
* Bad, because it was slower than the staging plane: the frame map reads four samples and a
  neighbour for every pixel, each from another line. On 8 threads the pattern check took 113 to
  138% of the time of the staging plane, and on one thread 81 to 122% in one round and 121 to
  150% in the next.

### Transpose the plane for columns, and shear it for the diagonals

The luminance plane is copied so that each column, or each diagonal, becomes a row, and the scan
of rows runs on the copy.

* Good, because every direction becomes rows, and rows fit bands.
* Bad, because each direction needs a copy of the luminance plane, 8 MB per copy at 1920 by 1080,
  a sheared plane is wider than the frame, and the samples still have to go back to the order of
  the pixels.

## More Information

[docs/performance.md](../performance.md) holds the measurements of the chosen option. The options
that lost were measured with a scratch example in the manner of `pattern_speed`: the pattern check
of one detector of ITU-R BT.1702-3 on the six frames of the
[pattern model's cost table](../architecture/pattern-model.md#cost) at 1920 by 1080, 60 frames,
each build after the other on the shared 24-core machine of `docs/performance.md`. The lists of
kept samples against the scan on one thread at a load of 10 to 12; the samples in line order
against the staging plane at a load of 5 to 13.
