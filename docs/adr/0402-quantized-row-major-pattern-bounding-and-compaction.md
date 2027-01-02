---
status: accepted
date: 2026-12-17
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Quantized row-major pattern bounding and compact frame-map construction

Narrowed by [ADR 0746](0746-only-the-map-of-the-stripes-reads-lists-of-edges.md): with AVX2 the area of the strong
runs is worked out without lists of edges, and only the map reads the lists.

## Context and Problem Statement

[ADR 0385](0385-bound-pattern-area-before-classifying-motion.md) bounds pattern area before
classifying motion so frames without qualifying patterns avoid detailed motion tracking. When all
six rule sets run together, three independent pattern detectors (ITU-R/NHK, Ofcom and ISO) inspect
every 1080p frame across four scan directions. Scanning full 32-bit luminance planes on every line
in all four directions still dominated all-six CPU time on 1080p feature films. How can spatial
pattern bounding and short-pattern presence-map construction eliminate redundant per-pixel work
while guaranteeing zero false negatives and byte-identical detailed maps?

## Decision Drivers

* Never miss any qualifying pattern pixel, tile or short-pattern warning across all four scan
  directions and 16x16 cross-direction coherence rules.
* Keep hot scanning state inside 32 KiB E-core L1D and L1I caches on baseline x86-64 SSE2.
* Preserve byte-for-bit identical JSON and HTML outputs across all six rule sets.
* Avoid speculative or lossy heuristics that alter motion history or miss odd-line incoherent
  patterns.

## Considered Options

* Quantized `i16` L1D-tiled row-major bounding with exact hitting-set sampling, Boyer-Moore probing and single-pass compaction
* Keep full-resolution 32-bit directional scanning on every frame
* Use coarser sub-50% column/diagonal sampling or relaxed cross-photometry thresholds

## Decision Outcome

Chosen option: "Quantized `i16` L1D-tiled row-major bounding with exact hitting-set sampling,
Boyer-Moore probing and single-pass compaction", because it proves exact area bounds using an
L1D-resident 4 KiB quantized tile (`1/256 cd/m2` `i16`) with exact 32-bit boundary refinement only
when quantized margins are ambiguous, cutting pattern bounding CPU substantially with zero parity
drift.

`crates/seizurecheck-core/src/pattern/scan_q.rs` quantizes luminance tiles (`TILE_W = 240`, 4 KiB)
on the fly into `i16` (`1/256 cd/m2`) and scans rows, columns and diagonals in row-major order into
compact 8-byte `EdgeQ` records. When sampled bounding is permitted, columns sample every second
column (`1-of-2`) and diagonals sample two of every three lines (`d % 3 != 2`), which is the
mathematically minimum exact hitting set that preserves 16x16 cross-direction coherence and distance-1
and distance-2 fine/coarse diagonal checks. Full unsampled scans run at mandatory temporal
checkpoints (`<= 0.5 s`) and whenever sampled bounds cannot prove a frame clean.

Candidate lines are ordered by descending edge count and probed right-to-left with a single-pass
Boyer-Moore loop that refines ambiguous quantized crossings against exact 32-bit luminance only on
demand, aborting immediately once lower bounds exceed 25% area. When a frame requires a presence
map (`compact_planes`), dense frames execute a fused single-pass four-direction compaction kernel
(`AllWithFineMask`) and reuse compatible probed-clean proofs across detectors (`pair_clone`).

### Consequences

* Good, because the 4 KiB quantized tile stays L1D-hot, 8-byte `EdgeQ` records halve edge-buffer
  traffic, and descending-edge-count Boyer-Moore probing rejects noise lines on the first step and
  busts dense frames in tens of lines.
* Good, because the `1-of-2` column and `2-of-3` diagonal hitting sets are proven sound against all
  16x16 cross-direction coherence and fine/coarse diagonal rules, and mandatory unsampled checkpoints
  keep `UncountedPattern` exact.
* Good, because single-pass `AllWithFineMask` compaction avoids double edge scans and read-modify-write
  passes on dense frames.
* Bad, because a sampled scan proves nothing about the stripes that the tile tests drop, even when it
  finds none at all. So each such frame keeps its luminance until the next checkpoint, and is counted
  exactly if that one is over a limit. Calm video takes more memory for that, up to 0.15 GB at 1920 by
  1080 and 0.57 GB at 3840 by 2160 in the clips measured, with a peak still below that of detailed video
  ([Calm video and the later count of stripes](../performance.md#calm-video-and-the-later-count-of-stripes)).
* Bad, because `scan_q.rs` and `scan.rs` must keep quantized margin proofs aligned with exact 32-bit
  contrast and regularity formulas whenever pattern rules change.

### Confirmation

Run `cargo test --locked -p seizurecheck-core --lib -- pattern::` and
`cargo test --locked -p seizurecheck-core --test pattern` to verify quantized bounding, sampled
hitting-set bounds and compact frame maps match the detailed reference detector across every
synthetic and real-footage test case.

## Pros and Cons of the Options

### Quantized `i16` L1D-tiled row-major bounding with exact hitting-set sampling, Boyer-Moore probing and single-pass compaction

Scan 4 KiB `i16` luminance tiles in row-major order using proven hitting-set sampling, exact 32-bit
refinement on boundary cases, descending-edge Boyer-Moore probing and single-pass compaction.

* Good, because hot inner loops fit in 32 KiB L1I/L1D caches and avoid scanning unprobed lines at
  32-bit precision.
* Good, because every conservative bound refines against exact 32-bit luminance before accepting or
  rejecting an edge near threshold.
* Bad, because maintaining both quantized fast paths and exact refinement paths increases code size
  in `pattern/`.

### Keep full-resolution 32-bit directional scanning on every frame

Run full 32-bit four-direction scanning across every line of every frame for each pattern detector.

* Good, because there is no quantization margin logic to maintain.
* Bad, because full 32-bit scans across three detectors dominate all-six CPU time on 1080p video.

### Use coarser sub-50% column/diagonal sampling or relaxed cross-photometry thresholds

Sample fewer than half of columns or fewer than two-thirds of diagonals, or certify one photometry
from another using a relaxed contrast threshold.

* Good, because fewer lines would be scanned per frame.
* Bad, because both approaches are mathematically unsound: sub-50% column or sub-66.7% diagonal
  sampling can miss a coherent 70.8% pattern tile, and pattern regularity (`within(3/8)`) is
  non-monotonic in contrast threshold, producing false negatives.
