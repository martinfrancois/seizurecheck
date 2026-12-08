---
status: accepted
date: 2026-12-01
decision-makers: [martinfrancois]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# The code values of 8-bit video are kept in 8 bits

Narrowed by [ADR 0359](0359-the-frame-map-built-one-direction-at-a-time-may-take-2-6-percent-more-time.md):
by martinfrancois's decision of 2026-12-07, the frame map built one direction at a time may take the
2.6% more time measured on four threads on the fast cuts clip, and the 1% rule stays for every
other change.

## Context and Problem Statement

The analysis keeps the R'G'B' code values of the newest frames, so that a red transition can read
a pixel's chromaticity when its saturated-red flag changes
([ADR 0067](0067-red-detection-keeps-code-values-and-measures-chromaticity-on-demand.md)). It kept
them in 16 bits per component for every bit depth: 6 bytes per pixel and frame, 18 bytes per
pixel for the three frames it keeps at 30 frames per second.
[ADR 0302](0302-a-3840-by-2160-analysis-under-the-pattern-rule-sets-stays-above-1-gb.md) lists
8-bit code values for 8-bit video as one of three ways to hold less per pixel, and says that each
needs a measurement of time of its own
([issue 54](https://github.com/martinfrancois/seizurecheck/issues/54)). Can the analysis keep the code
values of 8-bit video in a byte each without making it slower or changing a result?

## Decision Drivers

* Every report stays the same byte for byte, on any number of threads.
* No unsafe code: the core crate forbids it.
* A change for memory is kept only when a measurement shows the gain, and it must not make the
  analysis slower ([ADR 0302](0302-a-3840-by-2160-analysis-under-the-pattern-rule-sets-stays-above-1-gb.md)).

## Considered Options

* Keep the code values in the narrowest type of the bit depth, and read them through one trait
* Keep 16 bits for every bit depth
* Keep the type and convert each pixel as it is read

## Decision Outcome

Chosen option: "Keep the code values in the narrowest type of the bit depth, and read them through
one trait", because it holds less for 8-bit video and all arithmetic still runs on 16-bit values.
Measured against `main` at 9ceed5bd in three rounds, the 8-bit runs at 1920 by 1080 peaked 17.5 to
18.0 MiB lower, and the 4K clip at 60 frames per second, which keeps five frames, 120.1 MiB lower.
It is slower on some content: one thread took 1.0% longer on flashing sRGB frames at 1920 by 1080
and at 3840 by 2160, and 0.8% longer on PQ 10 bit, which keeps 16 bits. On the two clips and the
other generated content the times of the two builds overlapped.

That cost breaks the driver of ADR 0302 that a change for memory must not make the analysis
slower. martinfrancois decided on 2026-12-01 to allow up to about 1% of time for a saving of memory,
as a named exception to that driver. This record narrows ADR 0302 by that exception: a change for
memory is kept when a measurement shows the gain and the analysis is at most about 1% slower on
any measured content.

The analysis picks the type once, from the bit depth of the frame format it is made for: a byte
per component when the highest code value of the bit depth fits a byte, 16 bits otherwise. The
conversion of a row, the photometry, the red tests and the bounds of a changed picture take the
code values through the trait `CodeValues`. They widen them to 16 bits before any arithmetic or
lookup. Three tests of whether a pixel or a row changed compare the stored values directly, which
gives the same answer at either width, since narrowing keeps every value of 8-bit video.

A frame holds no sample above the highest code value of its bit depth, and the conversion from
Y'CbCr clamps to it, so narrowing never meets a value above 255. It saturates at 255 instead of
panicking, which keeps a panic out of the loops over the pixels; a debug build asserts the bound.

### Consequences

* Good, because an analysis of 8-bit video holds 3 bytes per pixel less for each frame it keeps: 9
  for the three frames kept at 30 frames per second, about 19 MB (17.8 MiB) at 1920 by 1080 and
  75 MB (71.2 MiB) at 3840 by 2160, and more at higher frame rates, which keep more frames.
* Bad, because the red tests and the photometry exist twice in the program, once per width. With
  two callers each, the two per-pixel steps of WCAG's gradual red were no longer inlined, which
  cost 1% more instructions on red frames of 10-bit video, so they are marked to be inlined
  always.
* Bad, because 8-bit content counts 0.3% to 0.8% more instructions, for the narrowing of each
  frame's code values and the widening where they are read, and one thread takes up to 1.0% longer
  on flashing frames. PQ 10 bit takes 0.8% longer with 0.08% fewer instructions, which the
  measurements do not explain.
* Neutral, because 10-bit and wider video keeps 16 bits and gains nothing.

### Confirmation

`only_an_analysis_of_8_bit_video_keeps_its_code_values_in_a_byte` and
`a_byte_gives_back_the_code_values_it_keeps` in `crates/seizurecheck-core/src/analysis/stages.rs`
check the choice of the type and the way to a byte and back. The pinned digests of
`generated_digest.rs`, which hold packed R'G'B' at 8 bits and Y'CbCr at 8 and 10 bits,
`result_digest.rs`, the pattern tests and the real footage stay as they are. The figures come back
with the commands in [Performance](../performance.md#the-code-values-of-8-bit-video-in-8-bits).

## Pros and Cons of the Options

### Keep the code values in the narrowest type of the bit depth, and read them through one trait

The history of code values holds `[u8; 3]` for 8-bit video and `[u16; 3]` otherwise. The stages
that read it are generic over the two types, and the analysis chooses one of them at each of its
three readers.

* Good, because 8-bit video holds half the bytes for its code values.
* Good, because no arithmetic runs on 8-bit values: every reading widens to 16 bits before it
  computes, and the tests of whether a pixel changed compare values that narrowing kept exactly.
* Bad, because the readers are compiled twice.

### Keep 16 bits for every bit depth

The code values stay as they were.

* Good, because the program has one version of each reader.
* Bad, because 8-bit video keeps 9 bytes per pixel it never uses at 30 frames per second.

### Keep the type and convert each pixel as it is read

The history holds a plane of either width behind one enum, and each read of a pixel matches on
it.

* Good, because each reader exists once, and it saves the same memory.
* Bad, because every read of every pixel takes a branch, in the loops the red tests run over all
  pixels of every frame. Its cost was not measured.

## More Information

Measured on 2026-12-01 on `main` at 9ceed5bd and on this change, release builds, each run behind
`taskset -c 8-11` on four efficiency cores, in turn, three rounds.
[Performance](../performance.md#the-code-values-of-8-bit-video-in-8-bits) has every figure, an
earlier comparison against c42af22c that showed no time difference, and the commands. The peak of
the red flashes moved by 24 MiB between runs of one build and did not show the 18 MiB.

Two versions before this one were dropped. One narrowed with a check that panics on a value above
a byte and left the gradual red steps as they were; the other narrowed each packed pixel through
`[u16; 3]`. [Performance](../performance.md#the-code-values-of-8-bit-video-in-8-bits) has their
figures. The other two options of ADR 0302, the frame map one direction at a time and frame
numbers in 16 bits, stay open in issue 54.
