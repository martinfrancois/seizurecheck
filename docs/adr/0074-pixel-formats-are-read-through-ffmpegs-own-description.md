---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Pixel formats are read through FFmpeg's own description

Narrowed by [ADR 0246](0246-read-additional-chroma-layouts-with-sample-repetition.md), which admits the three additional chroma layouts through FFmpeg descriptors.


## Context and Problem Statement

A frame of the analysis core holds packed R'G'B' or planar Y'CbCr with 4:4:4, 4:2:2 or 4:2:0
chroma, at 8 to 16 bits, as 16-bit code values
([ADR 0059](0059-frames-own-their-samples-as-16-bit-values-and-are-checked-once.md)). FFmpeg 9.0
has more than 200 pixel formats: planar and packed, with and without padding bits, in both byte
orders, with a palette, with alpha. FFmpeg must not convert colours or scale, because the core
does its own conversion with exact integers
([ADR 0058](0058-convert-ycbcr-to-rgb-code-values-of-the-same-depth-and-range.md)). How does the
decoder turn the samples FFmpeg hands over into a frame?

## Decision Drivers

* The code values of the file must arrive unchanged.
* Every format a frame can hold should be readable, also one no fixture uses yet.
* A format a frame cannot hold must be refused with its name.
* A new FFmpeg version must not need a new table.

## Considered Options

* One reader driven by FFmpeg's description of each format
* A table written by hand, one entry per supported format
* Let FFmpeg's scaler convert everything to a few formats

## Decision Outcome

Chosen option: "One reader driven by FFmpeg's description of each format", because FFmpeg
describes for every format where each component sits, and one reader for that description covers
all formats without copying their layouts into seizurecheck.

* For each component the description gives the plane, the step between samples, the offset, the
  shift and the depth. The reader takes a byte when shift plus depth is at most 8, and otherwise a
  16-bit word in the byte order of the format.
* Refused by name: hardware and bitstream formats, Bayer patterns, floating-point samples, XYZ,
  formats whose components differ in depth, depths below 8 or above 16, two-component formats
  other than grey with alpha, and chroma layouts other than 4:4:4, 4:2:2 and 4:2:0.
* A palette format is read through its palette into packed R'G'B'.
* A grey format has one component. With the identity matrix tag, as PNG and its relatives write
  it, the frame is R'G'B' with the three components equal. Otherwise the frame is 4:2:0 Y'CbCr
  with the chroma at its neutral value.
* Alpha is handled by [ADR 0076](0076-transparent-pictures-are-put-on-a-white-backdrop.md).

### Consequences

* Good, because 4:4:4, 4:2:2 and 4:2:0 at every depth from 8 to 16, planar, semi-planar and
  packed, need no code of their own.
* Good, because a refusal names the format, so a user can convert the file or ask for support.
* Bad, because the reader handles one sample at a time and is slower than a loop written for one
  format. On a 1080p 8-bit 4:2:0 video it takes 1.8 ms per frame
  ([ADR 0083](0083-decoders-run-bit-exact-with-frame-threads.md) has the measurement).
* Bad, because 4:1:1, 4:1:0 and 4:4:0 video, which DV and some old codecs use, is refused until
  the core's frame can hold those layouts.

### Confirmation

`every_pixel_format_is_read_sample_for_sample` in `crates/seizurecheck-decode/tests/decode/lossless.rs`
decodes one raw file per format and compares every sample with the frame the test generator
rendered. `pixel_formats_without_a_frame_are_refused_by_name` in `refusals.rs` covers the
refusals. The unit tests in `src/picture.rs` cover layouts that no container carries as raw video.

## Pros and Cons of the Options

### One reader driven by FFmpeg's description of each format

The reader asks FFmpeg for the description of the decoder's pixel format and builds its plan from
it once per file.

* Good, because the layout of a format has one source, the library that produced the samples.
* Bad, because a wrong description in FFmpeg would be read as it is. The lossless fixtures would
  show it.

### A table written by hand, one entry per supported format

Each format would get an entry with its planes and shifts, and anything else would be refused.

* Good, because each entry could have a loop made for it.
* Bad, because every entry is a chance for a wrong plane or shift. The tests of this crate keep
  such a table on purpose, as a second statement to compare the reader with.

### Let FFmpeg's scaler convert everything to a few formats

`libswscale` would turn every input into, say, 16-bit planar 4:4:4.

* Good, because the reader would know three formats.
* Bad, because the scaler rounds, dithers and resamples chroma in ways that differ between
  versions and processor features, and the verdict must not depend on them.
* Bad, because the decode-only build would have to include the scaler.
