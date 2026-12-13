---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Frames own their samples as 16-bit values and are checked once

Narrowed by [ADR 0246](0246-read-additional-chroma-layouts-with-sample-repetition.md), which adds the three chroma layouts to the frame contract.

Narrowed by [ADR 0396](0396-native-8-bit-planar-ycbcr-frame-storage.md), which stores 8-bit planar Y'CbCr frames natively in 8-bit vectors alongside the 16-bit layout.


## Context and Problem Statement

`Frame` is the only input of the analysis core. A decoder, the test generator and later a browser
front end build frames. The analysis model lists what a frame holds: its size, an integer
timestamp with a rational time base, packed R'G'B' or planar Y'CbCr at 8 to 16 bits, a colour
description and the field order. It does not say how the samples are stored or who checks them.
How does a frame hold its samples?

## Decision Drivers

* `seizurecheck-core` forbids `unsafe` and knows nothing about FFmpeg's buffers.
* Stages after the frame must not need to check plane sizes or sample values again.
* One code path to test, for every bit depth.
* The copy a decoder makes per frame must be small next to the analysis of that frame.

## Considered Options

* Owned planes of 16-bit samples, checked when the frame is built
* Borrowed planes with a stride, in bytes or 16-bit words as the decoder has them
* Planes generic over the sample type

## Decision Outcome

Chosen option: "Owned planes of 16-bit samples, checked when the frame is built", because it
gives the stages one sample type and one layout, needs no lifetime in the analyser's interface,
and the copy is small: photometry of a 1920 by 1080 frame takes 12 to 29 ms on one core, while
the samples of an 8-bit 4:2:0 frame of that size are 6 MB as 16-bit values.

* A packed frame holds R', G', B' per pixel in one vector. A planar frame holds three vectors.
  Rows follow each other without padding.
* `Frame::new` refuses an empty frame, a plane of the wrong size, a sample above the highest code
  value of the bit depth, and a matrix that does not fit the layout. A frame that exists is valid.
* 4:4:4, 4:2:2 and 4:2:0 chroma are supported. A chroma plane of an odd-sized frame rounds up.

### Consequences

* Good, because conversion and photometry index planes and tables without a second check.
* Good, because a wrong decoder setup fails at the first frame with an error that names the plane.
* Bad, because an 8-bit frame takes twice the memory of its file format while it is analysed.
* Bad, because a decoder copies every frame once, and `Frame::new` reads every sample once to
  check it.
* Neutral, because other chroma layouts, such as 4:1:1, need a new variant when a file needs one.

### Confirmation

`crates/seizurecheck-core/tests/frame.rs` has one test per refusal. The timings come from a release
build on one core of an x86-64 machine shared with other work, 20 runs each on a frame of random
samples: 12.3 ms for packed sRGB and 29.4 ms for 4:2:0 BT.709 video.

## Pros and Cons of the Options

### Owned planes of 16-bit samples, checked when the frame is built

The frame owns `Vec<u16>` planes for every bit depth.

* Good, because it is the least code and has no lifetime.
* Bad, because of the copy and the doubled memory for 8-bit video.

### Borrowed planes with a stride, in bytes or 16-bit words as the decoder has them

The frame would point into the decoder's buffers and carry a row stride per plane.

* Good, because nothing is copied.
* Bad, because reading 16-bit samples out of a decoder's byte buffer needs an alignment check or
  `unsafe`, in a crate that forbids it.
* Bad, because every stage would handle two sample widths and padded rows.

### Planes generic over the sample type

`Frame<S>` with `S` as `u8` or `u16`, and stages generic over it.

* Good, because 8-bit video keeps its size.
* Bad, because the analyser, the photometry and every test would carry the type parameter, and
  each stage is compiled and tested twice.

## More Information

Look at this record again when the decoding crate exists and can measure the copy on real files.
Conversion and photometry read rows through `rgb_row` only, so a later change of the storage
touches that function and the code that builds frames.
