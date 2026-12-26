---
status: accepted
date: 2026-12-13
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Native 8-bit planar Y'CbCr frame storage

Narrowed by [ADR 0660](0660-a-dropped-frame-gives-its-planes-back-to-the-decoders-of-its-file.md): a frame returns its planes itself when it is dropped, and all
decoders of a file share one `PlanePool`.

## Context and Problem Statement

[ADR 0059](0059-frames-own-their-samples-as-16-bit-values-and-are-checked-once.md) stored every
frame's planes as `Vec<u16>` so all bit depths shared one layout. At 1920 by 1080, an 8-bit 4:2:0
frame holds 3.1 MB of bytes in FFmpeg's buffers but expands to 6.2 MB of `u16` values, doubling
decode copy work, memory bandwidth across queues and capture rings, and large heap allocations on
musl where allocations at or above 128 KB contend on the kernel's `mmap` lock. How should 8-bit
planar Y'CbCr frames be stored and recycled without adding `unsafe` code to `seizurecheck-core`?

## Decision Drivers

* Preserve `#![forbid(unsafe_code)]` in `seizurecheck-core`.
* Keep every converted R'G'B' code value bit-for-bit identical to the 16-bit planar path.
* Halve frame copy and memory footprint for 8-bit planar Y'CbCr video.
* Reuse large sample plane buffers across decoded frames to avoid repeated `mmap` and `munmap`
  page faults on musl.

## Considered Options

* Add `Pixels::PlanarYCbCr8` and a reusable `PlanePool` alongside `Pixels::PlanarYCbCr`
* Keep all frames as `Vec<u16>`
* Make `Frame` generic over the sample type

## Decision Outcome

Chosen option: "Add `Pixels::PlanarYCbCr8` and a reusable `PlanePool` alongside
`Pixels::PlanarYCbCr`", because 8-bit planar Y'CbCr frames keep their native 1-byte samples without
changing the `Frame` type signature or disturbing 10-bit and 16-bit paths.

`Pixels::PlanarYCbCr8` stores `y`, `cb` and `cr` as `Vec<u8>` with `ChromaSubsampling`. Because
every `u8` lies in `0..=255`, `Frame::new` validates only plane lengths and bit depth `8`, skipping
the per-sample bounds loop. `conversion::rgb_band_into_8` converts 4:2:0 row pairs directly from
`u8` planes using exact precomputed 8-bit chroma offset tables (`Table8`) that match
`Converter::convert` for every `(y, cb, cr)` triple. `PlanePool` caches returned `Vec<u16>` and
`Vec<u8>` buffers between `VideoFile` and `ParallelAnalyzer` so decoded frames recycle backing
allocations instead of repeatedly mapping and unmapping megabyte buffers.

### Consequences

* Good, because 8-bit 4:2:0 frame copies and retained capture-ring pictures take half the bytes and
  skip redundant range checks.
* Good, because `PlanePool` eliminates repeated large page faults during sustained streaming on
  musl.
* Good, because `seizurecheck-core` stays 100% safe Rust and 10-bit, 12-bit, 16-bit and packed RGB
  paths stay unchanged.
* Neutral, because callers matching `Pixels` handle one additional variant.

### Confirmation

Run `table8_matches_converter_for_all_8_bit_weighted_matrices` and
`planar_ycbcr8_matches_u16_across_subsampling_and_odd_dimensions` in
`crates/seizurecheck-core/src/conversion.rs`, and the decoder digest suite in
`crates/seizurecheck-decode/tests/decode/digests.rs`.

## Pros and Cons of the Options

### Add `Pixels::PlanarYCbCr8` and a reusable `PlanePool` alongside `Pixels::PlanarYCbCr`

Store 8-bit planar Y'CbCr frames in `Vec<u8>` planes recycled through a shared pool while keeping
16-bit and packed RGB variants unchanged.

* Good, because common 8-bit video halves memory traffic with zero API generics and no `unsafe`.
* Bad, because `Pixels` consumers match one extra enum variant.

### Keep all frames as `Vec<u16>`

Continue widening every 8-bit decoded plane into 16-bit vectors on frame construction.

* Good, because only one planar variant exists.
* Bad, because 8-bit video doubles copy cost, cache traffic and capture-ring memory.

### Make `Frame` generic over the sample type

Parameterise `Frame<S>` and downstream analysis stages over the sample integer width.

* Good, because one planar variant serves both widths.
* Bad, because generics propagate through `Analyzer`, photometry and tests, doubling compilation and
  complicating public types.
