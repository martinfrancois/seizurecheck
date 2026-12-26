---
status: "accepted"
date: 2026-12-26
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois]
---

# The still frames of the report are compressed at the fast level

## Context and Problem Statement

The HTML report holds the first and the last frame of each failure as PNG images
([ADR 0454](0454-a-failure-shows-its-first-and-its-last-frame.md)). A film can have thousands of
failures: the report of *Dominion* with all six rule sets has 5.51 GB, about 4.1 GB of it before
Base64. The images were written at the default level of the `png` crate, which takes about a tenth
of a second for one picture of a 1080p video. How much time should the size of the images cost?
([Encoding the still frames takes 25 times longer than it needs](https://github.com/martinfrancois/seizurecheck/issues/1056))

## Decision Drivers

* A check of a feature film has to become faster, and this work grows with its failures.
* The pictures keep every pixel, since outlines and marks are read off them.
* A report that is already large should not grow much.
* No new dependency for speed alone.

## Considered Options

* The fast level
* The default level
* The fastest level
* Levels 1 to 3 of the default method

## Decision Outcome

Chosen option: "The fast level", because it takes about a twenty-fifth of the time on camera
pictures and makes the images of two passages of a film 5 and 11% larger. The time saved matters
more than the larger report.

### Consequences

* Good, because the film above needs an estimated 830 to 900 s less processor time, out of 22,289 s
  for a check with all six rule sets. The film was not measured, and threads beside the analysis do
  this work, so the check does not become shorter by as much.
* Bad, because the report of a film grows by some hundred megabytes, and so does the file in which
  its pictures wait. That file must not be limited by memory any more, see
  [ADR 0671](0671-pictures-on-the-disk-do-not-count-as-memory.md).
* Bad, because flat pictures grow more: a page of small text to twice the size, colour bars to more
  than three times. Such images are small at either level.
* Neutral, because the bytes of an HTML report differ from those of an earlier version. Its
  pictures do not.

### Confirmation

`a_still_frame_is_compressed_at_the_fast_level_and_keeps_every_pixel` in
`crates/seizurecheck-report/src/html/mod.rs` reads the kind of compression from the PNG file,
compares its size with the fastest level and its pixels with the picture.

## Pros and Cons of the Options

### The fast level

`png::Compression::Fast`: a filter chosen for each row, then `fdeflate`, a compressor made for PNG
that looks for runs of zeros only. The `png` crate already depends on it.

* Good, because 47 pictures of a film took 0.20 s in place of 5.56 s on one thread.
* Good, because it falls back to storing the data where compression would make it larger.
* Bad, because it misses repeats in flat pictures.

### The default level

`png::Compression::Balanced`: level 6 of `flate2` with `miniz_oxide`.

* Good, because it gives the smallest files of the four.
* Bad, because it spends its time on finding repeats, which camera pictures hardly have.

### The fastest level

`png::Compression::Fastest`: `fdeflate` as well, with one fixed filter.

* Good, because it saves up to another millisecond for each picture.
* Bad, because the same images become 30 and 31% larger than at the default level.

### Levels 1 to 3 of the default method

`png::DeflateCompression::Level`.

* Good, because levels 2 and 3 keep flat pictures within a few percent of the default level, apart
  from a fractal.
* Bad, because they take at least three times as long as the fast level on camera pictures, for
  files a few percent smaller at best.

## More Information

Measured on 2026-12-26 with `png` 0.18.1, one thread, on the stills of two passages of 30 seconds
from *Dominion* at 1080p. Every image was decoded again and had the same pixels.

| Level | 22 pictures | 47 pictures |
| --- | ---: | ---: |
| Default | 2.03 s, 9,332,936 bytes | 5.56 s, 27,342,107 bytes |
| Fast | 0.08 s, 10,345,390 bytes | 0.20 s, 28,583,219 bytes |
| Fastest | 0.07 s, 12,266,850 bytes | 0.16 s, 35,471,868 bytes |

Other pictures, each 960 pixels wide, at the fast level against the default one:

| Picture | Default | Fast |
| --- | ---: | ---: |
| *Big Buck Bunny*, 4 frames | 460 to 838 kB | 1.01 to 1.08 times |
| *Tears of Steel*, 3 frames | 512 to 526 kB | 1.06 to 1.07 times |
| Even noise on grey | 874 kB | 1.16 times |
| Test picture with flat areas, 3 frames | 51 to 52 kB | 1.26 to 1.28 times |
| Mandelbrot set | 297 kB | 1.50 times |
| A page of small text | 138 kB | 2.00 times |
| Colour bars | 3 kB | 3.26 times |

[Performance](../performance.md#pictures-of-the-html-report) has the effect on a whole check.

Look at this again when the size of a report becomes a problem for its readers.
