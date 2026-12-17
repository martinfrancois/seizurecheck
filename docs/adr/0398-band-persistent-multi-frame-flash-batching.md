---
status: accepted
date: 2026-12-13
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Band-persistent multi-frame flash batching

Narrowed by [ADR 0401](0401-all-six-band-persistent-batching-and-bit-sliced-counters.md), which extends band-persistent batching to all six rule sets up to `K = 20` frames with 64-pixel bit-sliced counters and overlapped Phase 1b execution.

## Context and Problem Statement

[ADR 0394](0394-share-the-worker-pool-with-pattern-scans.md) fuses colour conversion, photometry,
transition detection and run-ring counting per 16-row band for one frame at a time. At 1920 by
1080, each frame still streams tens of megabytes of per-pixel state (`Extrema`, `ShareStates`,
`Counter` rings and history planes) out of L2/L3 cache to DRAM and crosses a thread barrier on
every frame. How can flash analysis keep per-pixel state resident in private L2 cache across
several consecutive frames while remaining bit-for-bit identical to single-frame analysis?

## Decision Drivers

* Keep per-band flash detection and run-ring state in private L2 cache across consecutive frames.
* Preserve bit-for-bit identical transition counts, warnings, failures, peak areas and timestamps.
* Reduce per-frame worker barriers and avoid large transient allocations that contend on musl's
  `mmap` lock.
* Fall back automatically to single-frame `Analyzer::offer` whenever any precondition is not met.

## Considered Options

* Process up to `K = 7` consecutive frames per 16-row band when safe preconditions hold
* Keep single-frame band dispatch
* Process entire chunks of frames across the whole frame before merging rule states

## Decision Outcome

Chosen option: "Process up to `K = 7` consecutive frames per 16-row band when safe preconditions
hold", because a single 16-row band at 1080p fits comfortably in each core's private L2 cache while
reducing DRAM traffic and worker barriers by up to 7x.

`Analyzer::offer_batch` inspects up to `MAX_BATCH_FRAMES = 7` queued frames through
`plan_band_batch`. Batching activates only when all active stages satisfy exactness preconditions
(whole-frame `Admitter::All`, single photometry without cutoffs, active `AsyncPatternBounds`,
aligned 1-to-2-frame lookbacks computed with `oldest_frame_compared`, and inactive red cohorts at
the batch start). `plan_band_batch` derives an exact safe batch length `k_safe` from each counter's
departure histogram (`hist_total_at`) so that no intermediate frame `0..k_safe - 1` can cross a
failure area limit; intermediate frames that could cross an extended-flashing warning threshold
compute per-band `BandRing::area_of` directly from L2-resident ring state.

Inside `run_band_batch`, each worker takes one 16-row band and steps through all `k` frames in
sequence using L2-resident 3-slot scratch rings for intermediate code values and red flags, writing
only the final lookback tail planes and per-frame luminance planes back to DRAM. Pre-batch `Arc`
history handles are dropped before pushing new planes into `History` so buffer recycling succeeds
without `mmap` churn, and `Counter` stores each pixel's head and last transition together in an
interleaved `HeadSlot` to halve cache misses during ring updates. After the parallel band sweep,
frames `0..k` commit their summaries, counter histograms, asynchronous pattern pre-scans and rule
states in strict frame order.

### Consequences

* Good, because per-pixel flash state (`Extrema`, red share states and packed `Counter` rings)
  stays hot in L2 cache across up to 7 consecutive frames, substantially cutting wall time and
  memory bandwidth on 1080p video.
* Good, because any frame that could trigger a failure, change format, activate a red cohort or
  fall outside the lookback preconditions seamlessly falls back to `Analyzer::offer`.
* Good, because all rule evaluations, warnings, failures and pattern pre-scans remain bit-for-bit
  identical to single-frame execution.
* Neutral, because `batch.rs` adds a dedicated fast path whose preconditions must stay aligned with
  single-frame lookback (`oldest_frame_compared`) and band-tail sizing invariants.

### Confirmation

Run `batch_matches_single_frame_across_25fps_lookback_short_band_warnings_and_red` in
`crates/seizurecheck-core/src/analysis/batch.rs`,
`band_ring_record_with_masks_and_area_of_match_counter` in
`crates/seizurecheck-core/src/flash/counting.rs`, and compare full-film JSON and HTML outputs
byte-for-byte against single-frame analysis.

## Pros and Cons of the Options

### Process up to `K = 7` consecutive frames per 16-row band when safe preconditions hold

Group up to 7 consecutive frames per band inside each worker while preserving exact lookback,
safe failure-horizon bounds and ordered per-frame commits.

* Good, because band state stays L2-resident across `K` frames and commits preserve exact single-frame
  ordering.
* Bad, because preconditions and safe-horizon bounds (`k_safe`, `need_near_area`) must be
  maintained alongside single-frame `Analyzer::offer`.

### Keep single-frame band dispatch

Run one parallel band sweep per frame across the whole frame before moving to the next frame.

* Good, because only one flash execution path exists.
* Bad, because every frame streams all per-pixel flash state through DRAM and hits a thread barrier.

### Process entire chunks of frames across the whole frame before merging rule states

Convert and measure full-frame planes for a batch of frames before running detection and counting
across the batch.

* Good, because it avoids per-band loop refactoring.
* Bad, because whole-frame planes exceed L2/L3 cache and do not improve cache locality.
