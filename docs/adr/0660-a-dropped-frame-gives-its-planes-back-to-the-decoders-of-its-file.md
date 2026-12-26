---
status: accepted
date: 2026-12-26
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A dropped frame gives its planes back to the decoders of its file

## Context and Problem Statement

[ADR 0396](0396-native-8-bit-planar-ycbcr-frame-storage.md) added `PlanePool`, so that a decoder
fills the planes of frames that nobody reads any more. Each place that read a frame last had to hand
it back. That worked only where one reader knew it was the last. Pass 1 shares a frame between the
analysis, the fingerprints, the window for the replay and the pictures for the report, and two readers
that let go at the same time both found another holder left. In two minutes of 1080p film under Ofcom
the pool had no plane to give for one request in five.

The other decoders of a file had no pool at all: the readers of the parallel replay, the replay of an
analysis in one pass and the reader for the marks on the pictures. The published Linux programs use
musl, which asks the system for every block of 128 KiB or more, so each plane of a 1080p frame costs
page faults there. How do the planes of every frame get back to the decoder that needs them next?

## Decision Drivers

* No reader of a shared frame has to know whether it is the last one.
* The peak memory stays within the estimates of
  [ADR 0576](0576-an-estimate-falls-when-a-change-removes-the-memory-it-was-measured-for.md).
* `seizurecheck-core` stays free of `unsafe` code.

## Considered Options

* The frame returns its planes when it is dropped, and the decoder options carry the pool
* Every reader hands its frame back, with a pool for each decoder
* The global allocator keeps large blocks

## Decision Outcome

Chosen option: "The frame returns its planes when it is dropped, and the decoder options carry the
pool", because the last holder of a shared frame is then the one that returns it, whoever that is, and
a decoder opened with a clone of the options shares the pool.

`Frame::returning_to` names the pool, and `Drop` for `Frame` gives the planes back. `Frame::into_pixels`
gives them to the caller for good. `Options::plane_pool` in `seizurecheck-decode` holds the pool, and a
clone of the options shares it. The decoders of one check run mostly one after the other, so the replay
starts with the planes that Pass 1 left. A check that starts over drops its options first and has a new
pool. A frame that the program builds itself from a decoded one, turned, enlarged or prepared by the
field model, belongs to no pool. The decoded frame behind it gives its planes back.

### Consequences

* Good, because the code that handed frames back is gone from the analysis, the replay and the pictures.
* Good, because the memory stays bounded. While all pictures have one size, a new plane is made only when
  none that fits waits. The frames in use and the pool together then hold about as many planes as were in
  use at once.
* Bad, because up to 48 planes of 8 bits and 48 of 16 bits can wait until the check has its results. In
  10-bit 4:2:0 that is 16 frames, about 100 MB at 1920 by 1080 and 400 MB at 3840 by 2160. In R'G'B'
  one plane is a whole frame, and 48 of them take about 600 MB and 2.4 GB.
* Neutral, because `Options` can no longer be compared with `==`. Nothing did.

### Confirmation

`the_last_holder_of_a_shared_frame_returns_its_planes` in `crates/seizurecheck-core/src/frame.rs` and
`a_dropped_frame_leaves_its_planes_to_the_next_frame_and_to_another_reader` in
`crates/seizurecheck-decode/tests/decode/lossless.rs`.

## Pros and Cons of the Options

### The frame returns its planes when it is dropped, and the decoder options carry the pool

A frame from a decoder holds a handle of the pool, and dropping the frame uses it.

* Good, because it also covers readers written later.
* Bad, because dropping a frame takes a lock for each plane.

### Every reader hands its frame back, with a pool for each decoder

The way of ADR 0396, with a pool added to each of the other decoders.

* Good, because a frame knows nothing about a pool.
* Bad, because two readers that finish together lose the planes, and because every new reader has to
  remember it.
* Bad, because each pool keeps up to 48 planes of its own.

### The global allocator keeps large blocks

A layer in front of the allocator that keeps freed blocks of 128 KiB and more for the next request.

* Good, because it covers every large buffer, not only planes.
* Bad, because a trial gained little time while it kept up to 128 MB, and with 256 MB or more the peak
  rose by 8% on two minutes of 1080p film under Ofcom.

## More Information

The figures are in [Performance](../performance.md#planes-and-small-buffers-that-are-used-again).
