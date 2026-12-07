---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Red detection keeps code values and measures chromaticity on demand

Narrowed by [ADR 0323](0323-the-code-values-of-8-bit-video-are-kept-in-8-bits.md): the code
values of 8-bit video are kept in 8 bits per component.

## Context and Problem Statement

A red transition compares a pixel with its earlier samples inside the lookback: whether exactly
one of the two is a saturated red, and whether the two colours are far apart on the CIE 1976 u'v'
diagram ([ADR 0048](0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md)). The
analysis model lists four values that photometry produces per pixel for this: the saturated-red
flag, the black flag and the coordinates u' and v'. The coordinates cost two integer divisions per
pixel. Almost no pixel of ordinary footage changes sides of the saturated-red test between two
frames, and only such a pixel needs its coordinates. What does the analysis keep per pixel for the
red test, and when does it compute the coordinates?

## Decision Drivers

* A video without red should cost little more than it did before red flashes were checked.
* Memory per pixel decides whether a laptop can analyse a video
  ([ADR 0065](0065-run-rings-hold-frame-numbers-in-one-plane-per-ring-place.md)).
* The result must be the one the analysis model defines, bit for bit.
* Only measured gains count.

## Considered Options

* Keep the R'G'B' code values and the saturated-red flag, and compute the coordinates for the
  pixels whose flag changed
* Compute and keep the flags and the coordinates of every pixel
* Keep the linear light of the three components instead of the code values

## Decision Outcome

Chosen option: "Keep the R'G'B' code values and the saturated-red flag, and compute the
coordinates for the pixels whose flag changed", because computing the coordinates of every pixel
doubles the time of photometry, 30.9 ms against 15.0 ms per 1920 by 1080 frame, and the code
values give the same coordinates later for the few pixels that need them.

* The analysis keeps the R'G'B' code values of the frames inside the lookback once, whatever the
  number of photometric models, as three 16-bit values per pixel.
* Per photometric model it keeps the luminance and the saturated-red flag of those frames.
* Red detection first compares the flag planes of the newest frame and of each earlier frame as a
  whole. When they are equal, no pixel has a red transition and the pass over the pixels is
  skipped.
* Otherwise, a pixel whose flag differs from an earlier sample gets its coordinates and those of
  the earlier sample from the code values, through the same integer steps as before. A pixel
  without light has no coordinates, which is the black flag of the analysis model.
* Counting skips a frame in which detection found no transition, and the flash area pass is
  skipped while no pixel has had more runs than the limit inside the counting window. Both
  apply to luminance transitions too.

### Consequences

* Good, because a still picture costs 8.9 ms per frame where it cost 8.4 ms before red flashes
  were checked, and black and white frames in turn 15.7 ms against 15.4 ms.
* Good, because SDR video under three rule sets needs two photometric models and still keeps the
  code values once: 24 bytes per pixel at 30 frames per second, where planes of flags and
  coordinates would take 36.
* Bad, because sRGB content has one photometric model, and there the code values and the flag
  take 21 bytes per pixel where the planes would take 18.
* Bad, because the coordinates of a pixel that flashes red are computed again for every frame
  it is compared with. Black and red frames in turn cost 44 ms per frame, almost three times
  black and white frames.
* Bad, because the run rings of red transitions are allocated for every video, with or without
  red: 29 bytes per pixel and counting stage. In total the analysis holds about twice the memory
  it held for luminance flashes alone.
* Neutral, because 8-bit content keeps 16-bit code values. Planes of 8 bits would halve those
  18 bytes and need a second code path.

### Confirmation

`crates/seizurecheck-core/tests/flash/red.rs` and `red_video.rs` hold the threshold tests, with
colours found by an independent computation in 60-digit decimal arithmetic. The digests in
`crates/seizurecheck-core/tests/flash/result_digest.rs` cover every red failure on Trace's videos.
`cargo run --release -p seizurecheck-core --example analysis_speed` measures time and memory again.

## Pros and Cons of the Options

### Keep the R'G'B' code values and the saturated-red flag, and compute the coordinates for the pixels whose flag changed

Photometry gives luminance and the flag. The coordinates come from the stored code values when a
comparison needs them.

* Good, because the two divisions run only for pixels that changed sides of the saturated-red
  test.
* Good, because the code values are stored once for all photometric models.
* Bad, because the worst case, a frame in which every pixel flashes red, computes coordinates for
  every pixel at every frame.

### Compute and keep the flags and the coordinates of every pixel

Photometry gives all five values, as the table of the analysis model reads.

* Good, because detection reads planes and computes nothing.
* Bad, because photometry takes twice as long for every frame of every video.
* Bad, because the planes exist once per photometric model.

### Keep the linear light of the three components instead of the code values

The table lookups run once, and the coordinates are computed later from the stored light.

* Good, because a pixel that is compared needs no second lookup.
* Bad, because linear light needs 32 bits per component and exists once per photometric model:
  36 bytes per pixel and model at 30 frames per second.

## More Information

Photometry alone, on 1920 by 1080 frames of random 8-bit sRGB colours, release build, one thread,
three rounds with the same result: 15.0 ms per frame for luminance, 30.9 ms for luminance, flags
and coordinates.

The whole analysis, measured with `cargo run --release -p seizurecheck-core --example analysis_speed`
on 14 November 2026 in the project's container on an x86-64 Linux machine, one thread, 150
frames of 1920 by 1080 at 30 frames per second. "Still" is one grey, "flashing" is black and
white frames in turn, "flashing red" is black and red frames in turn, "noise" is new random
samples in every frame. The peak memory includes the 12 MB frame being analysed. The example
prints it in kibibytes. The table shows megabytes of a million bytes, and each value is the
highest peak of one commit's runs in the row. The first value of each pair is the commit before
red flashes were checked, measured in the same hour.

| Content | Rule sets | Still | Flashing | Flashing red | Noise | Peak memory |
| --- | --- | --- | --- | --- | --- | --- |
| sRGB | ITU-R | 8.4, 8.9 ms | 15.4, 15.7 ms | 44.1 ms | 25.8, 45.1 ms | 114, 211 MB |
| sRGB | ITU-R and Ofcom | 7.9, 9.3 ms | 14.0, 16.9 ms | 45.4 ms | 25.8, 43.9 ms | 116, 211 MB |
| sRGB | ISO | 8.4, 8.7 ms | 17.2, 17.5 ms | 48.3 ms | 27.9, 44.7 ms | 116, 211 MB |
| sRGB | all three | 8.7, 8.8 ms | 23.6, 25.5 ms | 63.0 ms | 36.5, 58.9 ms | 172, 331 MB |
| SDR video | all three | 16.0, 16.5 ms | 36.4, 40.2 ms | 115.2 ms | 61.0, 103.3 ms | 284, 487 MB |

Without the three skips, the same commit measured 14.8 ms for the still picture and 20.6 ms for
the flashing one under ITU-R, and 30.7 ms and 53.6 ms for SDR video under all three.

Bytes per pixel at 30 frames per second: 18 for the code values of the newest three frames, 15
per photometric model for their luminance and flag, 1 per detection stage and 29 per counting
stage. sRGB content under the three rule sets has one photometric model, one detection stage and
two counting stages per kind of flash: 151 bytes per pixel, where luminance flashes alone took
71. SDR video has two photometric models, two detection stages and three counting stages per
kind: 226 bytes per pixel, where it took 113. A higher frame rate adds 6 bytes, and 5 per
photometric model, for each further frame inside the lookback.

Look at this again when HDR content adds photometric models, and when a decoder shows what real
footage costs. Run rings for red that are allocated at the first red transition would bring a
video without red back to 93 bytes per pixel for sRGB content under the three rule sets, at the
price of a memory need that depends on the content.
