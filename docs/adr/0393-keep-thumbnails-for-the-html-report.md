---
status: accepted
date: 2026-12-12
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Keep thumbnails for the HTML report

Narrowed by [ADR 0454](0454-a-failure-shows-its-first-and-its-last-frame.md): the last frame of a flash failure is kept too, under the same limit.

Narrowed by [ADR 0671](0671-the-replay-hands-out-the-last-frame-of-a-pattern-failure.md): so is the last frame of a pattern failure that the detailed replay finds.

Narrowed by [ADR 0674](0674-pictures-on-the-disk-do-not-count-as-memory.md): the limit applies to pictures in memory, not to those that wait on the disk.

## Context and Problem Statement

The CLI needs the first picture of each failure. Retaining full pictures
uses up the cache early in a long file. A missing picture near the end
requires another decode almost as long as the first. Which pictures should
the CLI keep?

## Decision Drivers

* Draw each outline on the same picture and at the same scale as before.
* Spend only the memory left after reserving space for analysis.
* Avoid decoding the end of a film again for one missing still.

## Considered Options

* Keep recent thumbnails by source position
* Keep full frames in arrival order

## Decision Outcome

Chosen option: "Keep recent thumbnails by source position". The parallel
check scales pictures at flash and pattern starts. It keeps the source
position and timestamp with each image. The latest positions take priority
even when a replay supplies earlier pictures out of order. The extra decode
in [ADR 0108](0108-still-frames-come-from-a-second-pass-over-the-file.md)
ends at the last missing picture.

### Consequences

Scaling costs time even for pictures later evicted. The cache takes at
most 4 GiB of RGB data. A timestamp mismatch prevents reuse. Several rules
can use the same picture with different outlines. The report encodes each
distinct set of dimensions and RGB bytes once and puts the results back
in the requested order.

### Confirmation

Run `parallel_still_encoding_preserves_order_and_handles_duplicate_rgb`.
Compare the complete HTML with a separate decode, including cases where
multiple failures start on one frame.

## Pros and Cons of the Options

### Keep recent thumbnails by source position

This stores the pixels needed in the report and shortens the prefix the
decoder must read again. It requires the report scale at capture time.

### Keep full frames in arrival order

This postpones scaling until the CLI knows which pictures it needs.
A late replay of early frames would displace pictures near the end.
