---
status: accepted
date: 2026-12-17
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# All-six band-persistent flash batching and bit-sliced counters

## Context and Problem Statement

[ADR 0398](0398-band-persistent-multi-frame-flash-batching.md) introduced band-persistent
multi-frame batching for single-photometry whole-frame rule sets (`Admitter::All`, up to `K = 7`
frames). When all six rule sets run together, the analysis simultaneously maintains two photometries
(BT.1886 and Ofcom's lookup table), seven luminance detectors, seven red-flash detectors, windowed
WCAG fine-pattern filtering, Trace synchrony gating, NHK/JBA relaxed-tier strengths and scene
changes, plus per-pixel run rings across multiple counters. Running all six rule sets through the
single-frame path streams hundreds of megabytes of per-pixel state per second through DRAM and
under-utilizes multi-core caches. How can all-six flash analysis stay L2-resident across consecutive
frames and overlap whole-frame admission work with the next batch without changing any verdict,
timestamp, warning or report byte?

## Decision Drivers

* Keep per-band flash detection, dual photometry and counter state resident in private L2 cache
  across consecutive frames on 1080p video.
* Preserve bit-for-bit identical JSON and HTML outputs across all six rule sets and any thread
  count.
* Avoid extra per-frame thread barriers and keep inner counting loops branchless on baseline x86-64
  SSE2 without hardware `POPCNT` or AVX2.
* Fall back automatically to single-frame `Analyzer::offer` whenever any frame or stage precondition
  does not hold.

## Considered Options

* All-six L2-tiled band batching (`K <= 20`) with 64-pixel bit-sliced counters and overlapped Phase 1b
* Extend ADR 0398's scalar `HeadSlot` batching directly to all six rule sets
* Keep all-six analysis on the single-frame band path

## Decision Outcome

Chosen option: "All-six L2-tiled band batching (`K <= 20`) with 64-pixel bit-sliced counters and
overlapped Phase 1b", because combining 64-pixel bit-sliced counting (`BitSlicedBand`), block-shared
twin counters, L1D-tiled dual photometry and overlapped `p1b(N) || p1(N+1)` execution cuts DRAM
traffic and counting CPU dramatically while keeping working sets within the 4 MiB shared E-core L2
cache.

`Analyzer::offer_all6_batch` (`crates/seizurecheck-core/src/analysis/batch_all6.rs`) groups up to
`ALL6_MAX_BATCH_FRAMES = 20` consecutive frames per 16-row band whenever all-six preconditions hold
(8-bit SDR Y'CbCr/RGB, aligned lookbacks, active bounded pattern analysis and compatible red
cohorts). Each band sweeps all `k` frames in 2-row tiles inside private L1D/L2 caches: Y'CbCr
conversion writes into a 3-slot tile ring, fused dual photometry emits both luminance planes and
block min/max bounds, branchless SSE2 detection produces 64-pixel transition bitmasks, and
64-pixel bit-sliced counters (`crates/seizurecheck-core/src/flash/counting_bs.rs`) update run
counts, twin-shared counters, relaxed-tier strengths and area snapshots in word-parallel bitwise
arithmetic with Barrett-reciprocal tile indexing.

Whole-frame Phase 1b work (WCAG fine-pattern filtering, Trace synchrony gating, window counting and
admission) for batch `N` runs concurrently with Phase 1 band execution for batch `N + 1` via
`bands.join`, while final rule commits and pattern submissions execute in strict frame order.

### Consequences

* Good, because per-pixel flash state stays cache-resident across up to 20 frames and 64-pixel
  bit-sliced counters replace branchy scalar ring updates with word-parallel bitwise operations.
* Good, because overlapping Phase 1b of batch `N` with Phase 1 of batch `N + 1` removes critical-path
  barriers without introducing dedicated oversubscribing threads.
* Good, because raising `K` beyond 20 was empirically shown to regress pattern temporal cache
  hit rates (`TemporalPatternTracker` staleness), making `K = 20` a measured cache/staleness sweet
  spot.
* Bad, because `batch_all6.rs` and `counting_bs.rs` add substantial specialized machinery that must
  remain bit-exact with single-frame `Analyzer::offer` and scalar `Counter`.

### Confirmation

Run `cargo test --locked -p seizurecheck-core --lib -- analysis::batch` and
`cargo test --locked -p seizurecheck-core --lib -- flash::counting_bs`, plus the workspace
`result_digest` and `generated_digest` tests comparing multi-threaded all-six outputs against
single-frame digests.

## Pros and Cons of the Options

### All-six L2-tiled band batching (`K <= 20`) with 64-pixel bit-sliced counters and overlapped Phase 1b

Batch up to 20 frames per band through L1D-tiled dual photometry, SSE2 detection and 64-pixel
bit-sliced counters while overlapping Phase 1b of the prior batch with Phase 1 of the next batch.

* Good, because bit-sliced counting processes 64 pixels per word in branchless baseline SSE2/scalar
  ALU instructions and keeps band state inside shared L2 cache.
* Good, because twin-shared counting avoids duplicate updates where detectors share identical
  transitions.
* Bad, because batch preconditions, bit-sliced layout invariants and overlapped Phase 1b state
  increase implementation complexity.

### Extend ADR 0398's scalar `HeadSlot` batching directly to all six rule sets

Reuse scalar per-pixel `HeadSlot` counters inside an all-six band batch loop without bit-slicing or
overlapped Phase 1b.

* Good, because it avoids maintaining a second bit-sliced counter representation.
* Bad, because scalar per-pixel counters across seven luminance and red stages exceed x86-64 GPR
  and L2 budgets and leave Phase 1b serialized behind Phase 1.

### Keep all-six analysis on the single-frame band path

Run all-six analysis one frame at a time through `Analyzer::offer`.

* Good, because only one execution path exists for all six rule sets.
* Bad, because every frame streams all dual-photometry, detection and counting state through DRAM
  and synchronizes all worker threads per frame.
