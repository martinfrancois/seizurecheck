---
status: accepted
date: 2026-12-27
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Bound Pass-1 pattern workers, replay concurrency and idle pools for the second memory reduction

Narrowed by [ADR 0701](0701-blocks-from-128-kib-get-a-mapping-of-their-own.md): `M_MMAP_THRESHOLD` is
128 KiB and `M_TRIM_THRESHOLD` is no longer set.

Narrowed by [ADR 0710](0710-the-replay-measures-two-frames-at-a-time.md): a replay batch holds 2 frames
instead of 4.

Narrowed by [ADR 0744](0744-a-frame-far-back-in-the-pattern-queue-waits-without-its-planes.md): a worker of the
pattern check gives the 16-bit planes of every frame back after its scan, not only of a frame that holds no pattern,
and a frame far back in the queue waits without them.

Narrowed by [ADR 0711](0711-share-one-six-entry-map-buffer-pool-across-parallel-replay-workers.md):
parallel replay workers share one 6-entry `MapBufferPool` without mid-batch trimming instead of
keeping one 8-entry pool per worker.

Narrowed by [ADR 0712](0712-finish-pending-pass1-flash-counts-and-release-pass1-pools-before-replay.md):
pending Pass-1 `SynchronyGate` flash counting stages finish before replay so their gate buffers,
run rings and kept twin or stand-in stages, together with `in_cells`, Pass-1 `map_pool` and
`options.plane_pool`, are released before parallel replay workers start.

## Context and Problem Statement

[ADR 0642](0642-bound-feature-film-memory-with-disk-spilled-stills-bitsliced-maps-and-allocator-tuning.md)
cut peak resident set size on the full two-hour 1080p *Dominion* film (`179,995` frames at 25 fps,
all six rule sets, `--threads 24`, JSON and HTML reports enabled) from 20.42 GiB RSS plus 6.30 GiB
swap down to 8.27 GiB (glibc) and 7.28 GiB (static musl archive at version 0.7.0). martinfrancois
then set a follow-up goal to cut feature-film memory footprint toward half of ADR 0642's 8.27 GiB
(`<= 4.13` GiB RSS with zero swap) while preserving bit-exact JSON and HTML output and keeping
full-film analysis within a target of under 16 minutes for all six rule sets and under 15 minutes
for Ofcom Annex 1 on a 24-core Linux machine (the pre-change musl build already met the Ofcom
target at 14m30.57s and missed only the all-six target at 19m35.36s;
[ADR 0405](0405-guard-feature-film-speed-against-a-pinned-baseline-in-ci.md) names 15 minutes).

Profiling full 1080p *Dominion* and multi-stretch excerpts after version 0.7.0 showed two separate
peaks:

1. **Parallel pattern replay (`6.24` to `7.28` GiB):** Four concurrent replay workers
   ([ADR 0404](0404-parallel-pattern-replay-with-shared-grey-planes-and-lpt-scheduling.md)) each
   held their own `Analyzer`, `MapBufferPool` (`8 x 16.6` MiB), up to 12-frame pipelined batches,
   up to 128 pretrial frames, and 16 to 24 look-ahead decoder frames, while dead Pass-1 buffers
   (Pass-1 `PatternDetector` maps, `PhotometryStage` spares, `Staging`, tier run-strength arrays,
   settled `LazyRedShare` rings, and `PlanePool`) remained resident across the Pass-1 to replay
   boundary.
2. **Pass 1 (`5.1` to `5.3` GiB):** High-concurrency Pass-1 runs kept a 256-frame HD `ReplayWindow`
   (`760` MiB at 1080p) plus concurrent `AsyncWindowReplay`, allocated up to 10+ pattern-bound
   worker scratch sets (`max_burst` + `flush_max_burst` + `caller_scratch`) with `max_in_flight = 80`
   and `lum_q_spares = 64`, retained `16.6` MiB `CompactPlanes` per worker and `15.8` MiB
   `PatternDetector::map`/`scratch_map` after rare dense frames, fanned out `compact_recent_range`
   and `eval_exact_dropped_batch` across all 24 threads simultaneously, and left glibc's
   `M_MMAP_THRESHOLD` at 1 MiB.

How should seizurecheck tighten Pass-1 and replay limits, buffer lifetimes and concurrency bounds to
drive feature-film peak RSS toward 4.13 GiB without changing any verdict or report byte and without
losing analysis speed?

## Decision Drivers

* Cut full 1080p all-six *Dominion* peak RSS toward `<= 4.13` GiB (half of ADR 0642's 8.27 GiB)
  with zero swap across both static musl and glibc builds.
* Preserve bit-exact JSON and HTML reports and identical exit codes across every rule set and
  thread count.
* Avoid regressing wall-clock time or CPU work (core-seconds) on *Dominion* passages, working
  toward the under-16-minute all-six goal (missed by the 19m35.36s pre-change musl build; Ofcom
  alone was already under 15 minutes at 14m30.57s; neither full-film time was measured here).
* Keep `seizurecheck-core` free of `unsafe` code (`#![forbid(unsafe_code)]`) and keep deterministic
  verdict modules free of floating-point arithmetic.
* Keep the `film_speed` peak-RSS CI ceilings in `docs/performance-baseline.toml` at or below their
  existing ADR 0642 values (never raising them).

## Considered Options

* Tighter Pass-1 and replay concurrency bounds, phase-boundary and idle-buffer release, chunked
  scratch fan-out, and glibc 256 KiB mmap threshold
* Keep four concurrent replay workers and shrink per-worker scratch pools (shared `MapBufferPool`,
  smaller `History::MAX_SPARES`, 6 steady pattern workers)
* Run post-Pass-1 pattern replay sequentially on a single worker

## Decision Outcome

Chosen option: "Tighter Pass-1 and replay concurrency bounds, phase-boundary and idle-buffer
release, chunked scratch fan-out, and glibc 256 KiB mmap threshold", because it cuts full-film
replay peak RSS from `6.24` GiB to `3.51` GiB, cuts Pass-1 peak RSS by 34% on the stripe-heavy
120-second four-hotspot passage (`5.26 -> 3.46` GiB) with byte-identical JSON and HTML output and
matches or improves elapsed wall time and CPU work on warmed alternating comparisons, cuts overall
peak RSS by 49.9% on the 580-second multi-stretch passage (`7.22 -> 3.62` GiB, where the base
peaked during replay) with byte-identical JSON output, lowers the full *Dominion* musl peak from
`7.28` GiB to `4.34` GiB (`40%` less; the `4.13` GiB goal was not reached in that run and its
elapsed time was excluded due to external load) with byte-identical JSON output, and a later build
containing three further Pass-1 fixes (alongside intervening lazy red-share, counting and batching
changes, so the three fixes were not isolated in that comparison) lowered the 21m30s to 24m30s
passage by `138` MiB and the 111m40s to 116m40s passage by `66` MiB (the full film has not yet been
measured with that build). All of those Pass-1 and full-film peaks were measured under the tighter
Pass-1 queue (`20..=24`) and burst-worker (`1`/`0`) limits before those Pass-1 limits were restored
to recover `+18.9%` first-pass elapsed overhead and paired with early `lum_q` return (`OracleOnly`)
and `MAX_LUM_Q_SPARES = 20` (peaks for the restored Pass-1 state with early `lum_q` return had not
yet been measured on the full film then. The [consequences](#consequences) have the peak of version 1.0.0).

This narrows [ADR 0404](0404-parallel-pattern-replay-with-shared-grey-planes-and-lpt-scheduling.md)
(capping parallel replay workers to 3 instead of up to 4), narrows
[ADR 0603](0603-prores-decodes-on-several-threads-when-their-pictures-fit.md) (lowering 24-thread
counted ProRes replay decoder pictures from 20 to 16), narrows
[ADR 0651](0651-a-parallel-pass-with-few-frames-at-once-runs-with-little-more-memory.md) (lowering
buffered parallel-replay decoded frames from up to 64 to up to 24), and narrows
[ADR 0642](0642-bound-feature-film-memory-with-disk-spilled-stills-bitsliced-maps-and-allocator-tuning.md)
(replacing the earlier pool, queue, batch and mmap-threshold limits with the measured values below).

1. **Post-Pass-1 replay concurrency and batch bounds (`seizurecheck-core`, `seizurecheck-cli`):**
   - `replay_worker_count` in `crates/seizurecheck-cli/src/run.rs` returns `(threads / 6).clamp(2, 3)`
     for `threads >= 8` (was `(threads / 6).clamp(2, 4)`): 2 workers on 8 to 17 threads and 3 from
     18 threads on, so a check on 24 threads holds three replay analyzers and `MapBufferPool`s
     instead of four. After the small parallel pass of
     [ADR 0651](0651-a-parallel-pass-with-few-frames-at-once-runs-with-little-more-memory.md) there
     are always 2, because that pass starts from 4.14 GB under all six rule sets at 1080p and the
     replay has to fit into the same memory.
   - `REPLAY_FRAMES_AHEAD` drops from `16` to `8` (`16` when a single reader remains, down from
     `24`), `pretrial_cap` in `replay.rs` drops from `128` to `32` at 1080p (`16` above 1080p),
     a replay batch holds `REPLAY_BATCH_FRAMES` (`4`) frames for every resolution and also for a
     single worker (was `16` for one worker on `>= 16` threads up to 1080p, `threads.clamp(4, 12)` on
     fewer threads or multi-worker 1080p, and `threads.clamp(4, 8)` above 1080p) with `shared_worker_pool` sized to
     `(photometries * 6).min(total_threads)` (`12` on all six at 24 cores),
     `batch_replay_chunk_size` caps at `clamp(2, 4)`, and each worker keeps its own `MapBufferPool`
     (`MAX_POOLED = 8`) rather than sharing one across workers.
   - `GREY_CODE_POOL_MAX` in `crates/seizurecheck-core/src/pattern/still.rs` drops from `24` to
     `12`. `History::MAX_SPARES` stays at `16` (`flash/history.rs`) because lowering it to `8` or
     `12` caused `+383k` minor page faults under Ofcom replay.
   - `run_precompute_replay_batch` (`analysis.rs`) recycles displaced `split_dual` `lum_q` buffers
     into empty `worker.witness_lum_q_b` slots instead of dropping and re-faulting `4.1` MiB planes
     per frame.
2. **Pass-1 pattern workers, queues and HD replay window (`seizurecheck-core`, `seizurecheck-cli`):**
   - `AsyncPatternBounds` keeps `(threads / 3).clamp(4, 8)` steady workers (`8` on 24 threads; 6
     workers saved only `38` MiB while costing `+28.4 s` user time on stripe-heavy footage, measured
     under the tighter limits given up below),
     restores `max_burst` to `threads.saturating_sub(max_concurrent + 2).min((threads / 3).max(2))`
     (`1` on 4 threads / 2 workers), `flush_max_burst` to
     `threads.saturating_sub(max_concurrent + 1).min(4).max(max_burst)`, and caller-thread draining
     inside `take_next_blocking`.
   - `AsyncPatternBounds` sets the default frame-count cap to `(max_concurrent * 8).clamp(48, 80)`
     (derived from `ALL6_MAX_BATCH_FRAMES = 20`: `48` on 4 to 6 workers and `64` on 8 workers at
     1080p) bounded by a `512` MiB retained-luminance-byte ceiling tracked across submission,
     ordered removal, exact/quantized/non-compact/mixed frames, and deferred `ready_pattern`
     results (scaling 4K to 16 quantized / 8 exact frames and 8K to 4 quantized frames, minimum 1).
     The earlier tighter Pass-1 limits (`max_burst = 1`, `flush_max_burst = 0`, no caller drain on
     `max_concurrent >= 6`, `max_in_flight = (max_concurrent * 4).clamp(20, 24)`, and
     `MAX_LUM_Q_SPARES = 24`) were given up because on three 60-second *Dominion* passages (24
     threads on 24 processors) they cost `+18.9%` first-pass elapsed time (`14.3` busy processors
     against `18.3` on the unmodified base: a 20-to-24-frame queue forced every 20-frame All-6
     batch to drain before submitting the next and starved pattern workers), whereas restoring both
     the queue and burst workers cut that elapsed overhead to `+1.9%` (`18.2` busy processors,
     `4,126` MiB peak before early `lum_q` return and the `20`-spare cap).
   - Proven-clean Pass-1 frames downgrade `BoundPlane::Quantized` to `BoundPlane::OracleOnly`
     directly on pattern workers and return each `4.1` MiB `Vec<i16>` immediately to
     `PhotometryStage::lum_q_spares` (preserving the exact `(Frame, Photometer)` oracle for
     deferred `clears_plateau` and probe-history materialization, while leaving `BoundPlane::Exact`
     untouched), and `PhotometryStage::MAX_LUM_Q_SPARES` drops from `64` to
     `ALL6_MAX_BATCH_FRAMES` (`20`) idle planes per photometry stage.
   - `P1B_SYNC_SCRATCH_POOL_CAP` drops from `8` to `6` (`flash/admission.rs`),
     `P1B_INTEGRAL_POOL_CAP` drops from `12` to `6` (`batch_all6.rs`), and `packed_u64_cap` drops
     from `(12288 / bands).clamp(32, 160)` to `(5440 / bands).clamp(64, 80)`.
   - `plan_parallel_schedule` in `run.rs` caps `recent_budget` to `pixels * 96` (`190` MiB, about
     64 tightly packed 8-bit 4:2:0 frames at 1080p, or 63 including 128 bytes of metadata per
     frame) for HD+ frames (`pixels > 500_000`) while keeping `pixels * 6 * 256` on
     small frames so low-resolution 256-picture checkpoint tests stay unchanged, and `replay.rs`
     defers in-pass `AsyncWindowReplay` for every rule-set selection above `500_000` pixels
     (`replay_recent` runs once at end of Pass 1) while slicing in-window replay snapshots to the
     active stretch range.
3. **Phase-boundary release, lazy allocation and chunked scratch fan-out (`seizurecheck-core`):**
   - `release_pass1_flash_only` frees dead Pass-1 flash, counting, detection, tier run-strength,
     and batch pools before `flush_async_pattern_bounds` drains the final in-flight pattern frames;
     `release_pass1_buffers` additionally frees Pass-1 `PatternDetector`, `PhotometryStage`,
     `Staging`, `AsyncWindowReplay`, and settled `LazyRedShare` heap buffers (preserving
     lightweight status/test counters on settled `LazyRedShare`), and `options.plane_pool.clear()`
     releases pooled decoder planes after replay.
   - `Stillness` defers allocation of its per-pixel and per-tile working buffers until the first
     detailed observation (`ensure_allocated`), keeping Pass-1 bounds-only detectors and
     motion-synced peers at zero stillness scratch; `Counter::paced_pixels` evaluates directly on
     bit-sliced counters without unpacking.
   - `PatternDetector::release_bound_maps` releases Pass-1 `map`, `roles`, `spare_map`, and
     `recent.1.scratch_map` at Pass-1 bounds startup and whenever a detector leaves `OverMapped`
     (`63` to `126` MiB at 1080p).
   - `AsyncPatternBounds` workers track consecutive frames without a `CompactPlanes` scan and call
     `PreScanScratch::trim_compact()` after `64` calm frames (and `trim_for_idle_ledger()` on
     burst-worker idle), freeing up to `8 x 16.6` MiB on steady workers during calm video (plus
     burst-worker scratch on idle) with zero extra faults during active stripe bursts.
   - `compact_recent_range` (`bounds.rs`) chunks parallel scans to `2` concurrent `PreScanScratch`
     instances and `eval_exact_dropped_batch` (`analysis.rs`) chunks to `4` (trimmed back to `2`
     idle scratches via `trim_for_idle_ledger`), eliminating `+400` to `+600` MiB 24-thread
     transient spikes.
4. **glibc allocator threshold (`seizurecheck-cli`):**
   - `memory::configure_allocator` lowers `M_MMAP_THRESHOLD` on Linux glibc from `1 MiB` to
     `256 KiB` so sub-megabyte bitmask and block buffers bypass per-thread glibc arenas as well.

### Consequences

* Good, because post-Pass-1 replay peak RSS on full 1080p *Dominion* drops from `6.24` GiB to
  `3.51` GiB, 1080p passage peak RSS drops by 34% on the Pass-1-bound 120-second clip and by 49.9%
  on the replay-bound 580-second passage, and warmed alternating pairs on the stripe-heavy
  120-second passage are slightly faster in wall time, user time, system time and page faults than
  the unmodified base.
* Good, because paired `film_speed` peak RSS drops below the prior base at both 4 and 24 threads
  (`-158` MiB at 4t all six, `-22` MiB at 4t Ofcom, `-303` MiB at 24t all six, `-356` MiB at 24t
  Ofcom; all four figures were measured before `release_flash_on_feed_end` was enabled in
  `film_speed`, and the 24-thread figures were also measured before `film_speed` was aligned from 4
  replay workers to 2, while the 4-thread CI gate already used 2 workers under the old formula)
  without raising the ADR 0642 CI ceilings.
* Good, because 3 workers with batches of 4 frames keep most of the speed of the replay. On the
  580-second passage the replay takes 33.2 s with them, 37.0 s with 2 workers and batches of 6, and
  31.3 s with 4 workers and batches of 12. The peaks are 4.62, 4.00 and 6.76 GiB. For the whole
  film that is about 10 s less than with 2 workers, an estimate from the time an earlier run of the
  film spent in the replay. [Performance](../performance.md#workers-and-batches-of-the-replay) has
  all seven combinations.
* Bad, because with 3 workers the replay sets the peak on that passage, about 0.6 GiB above that of
  2 workers with batches of 6. The replay figures of the film in this record (`3.51` GiB) and its
  `4.34` GiB peak come from 2 workers with batches of 6. Later changes lowered the peak again: with 3
  workers and batches of 2, version 1.0.0 holds at most `3.94` GiB on the film
  ([the figures](../performance.md#full-dominion-at-version-100)), so the goal of `4.13` GiB is met.
* Good, because on the passages measured the replay stays within the memory of the small parallel pass. With
  `--memory 4.1GB` the 580-second passage peaked at 4.82 GB with 3 workers
  ([state 7](../performance.md#states-of-the-code-between-070-and-100)) and at 3.61 GB with 2
  ([state 8](../performance.md#states-of-the-code-between-070-and-100)), all six rule sets, 24 threads, both
  reports. Both programs were built the same way and wrote the same JSON and HTML reports, and each ran once.
  Stripes in four stretches of a 1080p video in 10-bit 4:4:4 peaked at 3.76 GB at most with 4.1 GB for all six
  rule sets, and at 1.36 GB at most with 1.6 GB for NHK/JBA, Ofcom, ITU-R BT.1702 or ISO 9241-391 alone.
  These runs had the start of that time. Since [ADR 0661](0661-the-musl-programs-allocate-with-mimalloc.md) the
  pass needs 4.14 GB, and 1.65 GB for NHK/JBA alone.
* Neutral, because only 24 threads were measured. Checks on 8 to 17 threads keep 2 workers, now with
  batches of 4 frames instead of up to 6, and no measurement shows what that does to their time.
* Bad, because lowering glibc `M_MMAP_THRESHOLD` to `256 KiB` can increase minor page faults on
  unpooled `256 KiB` to `1 MiB` allocations under glibc.
* Neutral, because the per-pixel memory estimates in `memory.rs`
  ([ADR 0576](0576-an-estimate-falls-when-a-change-removes-the-memory-it-was-measured-for.md),
  [ADR 0651](0651-a-parallel-pass-with-few-frames-at-once-runs-with-little-more-memory.md),
  [ADR 0652](0652-a-pair-of-close-frames-brings-a-memory-warning-of-its-own.md)) stay unchanged here
  for re-measurement after the combined 1.0.0 allocator and decoder changes settle, while
  `pictures_in_decoding` in `run.rs` drops from 20 to 16 pictures on 24 threads so ProRes asks for
  less memory ([ADR 0603](0603-prores-decodes-on-several-threads-when-their-pictures-fit.md)).

### Confirmation

* `cargo test -p seizurecheck-core --lib -- pattern::detector::bounds::tests analysis::pattern_async::tests pattern::still::tests::far_history_elision_joint_neighbor_ambiguity_caught frame::tests::plane_pool_clear_drops_cached_buffers flash::history::tests::recycle_caps_spares_at_max_spares`
* `cargo test -p seizurecheck-cli` (including `pictures_in_decoding` and `stripes_that_move_*`)
* Full `./ci/run ci/check.sh` and `.github/workflows/benchmark.yml`
* Warmed alternating comparisons and full *Dominion* measurements recorded in
  [Performance](../performance.md).

## Pros and Cons of the Options

### Tighter Pass-1 and replay concurrency bounds, phase-boundary and idle-buffer release, chunked scratch fan-out, and glibc 256 KiB mmap threshold

Runs the replay on at most 3 workers with batches of 4 frames while keeping per-worker `MapBufferPool`
and 8 steady Pass-1 pattern workers, releases dead buffers at phase boundaries and after calm
streaks, and chunks parallel scratch fan-out.

* Good, because it removes both the replay peak (`6.24 -> 3.51` GiB) and Pass-1 transient spikes
  without regressing wall time, CPU time or page faults on stripe-heavy footage.
* Good, because every bound is covered by fast deterministic unit tests in `ci/run` and adds no
  external crate dependency.
* Bad, because it spans multiple pool and lifecycle boundaries across `seizurecheck-core` and
  `seizurecheck-cli`, requiring care when later speed changes reuse or extend those buffers.

### Keep four concurrent replay workers and shrink per-worker scratch pools (shared `MapBufferPool`, smaller `History::MAX_SPARES`, 6 steady pattern workers)

Keeps up to 4 concurrent replay workers while lowering individual pool caps and steady pattern
worker counts to save memory.

* Good, because four independent replay stretches can still overlap at once.
* Bad, because measured ablations proved each individual pool squeeze backfired: sharing one
  `MapBufferPool` across replay workers cost `+70 s` user time (`+2.6%`) on the 580-second
  passage, lowering `History::MAX_SPARES` to `8` added `+383k` page faults under Ofcom, lowering
  `max_in_flight`/`MAX_LUM_Q_SPARES` below `20`/`24` added `+10.82 M` Pass-1 faults and `+80.4 s`
  kernel time while holding `max_in_flight` at `20..=24` with `max_burst = 1` /
  `flush_max_burst = 0` still cost `+18.9%` first-pass elapsed time (solved instead by the
  `48..=80`-frame / `512` MiB queue and restored burst workers paired with early `lum_q` return
  and `MAX_LUM_Q_SPARES = 20`), and lowering steady pattern workers from `8` to `6` saved only
  `38` MiB under those limits while costing `+28.4 s` user time on stripe-heavy footage.

### Run post-Pass-1 pattern replay sequentially on a single worker

Runs detailed pattern replay stretches one at a time on all 24 threads instead of up to 3
concurrent workers.

* Good, because only one replay `Analyzer` and one `MapBufferPool` exist at once.
* Bad, because a single replay worker cannot saturate 24 threads across serial Phase-2 commits and
  per-stretch decoder latency, giving away wall seconds needed for the under-16-minute full-film
  budget.

## More Information

* Full *Dominion* measurements, warmed alternating passage comparisons, and the rejected or
  abandoned Phase-2 memory experiments are documented in [Performance](../performance.md).
* Related records:
  [ADR 0404](0404-parallel-pattern-replay-with-shared-grey-planes-and-lpt-scheduling.md),
  [ADR 0405](0405-guard-feature-film-speed-against-a-pinned-baseline-in-ci.md),
  [ADR 0603](0603-prores-decodes-on-several-threads-when-their-pictures-fit.md),
  [ADR 0642](0642-bound-feature-film-memory-with-disk-spilled-stills-bitsliced-maps-and-allocator-tuning.md),
  [ADR 0651](0651-a-parallel-pass-with-few-frames-at-once-runs-with-little-more-memory.md),
  [ADR 0660](0660-a-dropped-frame-gives-its-planes-back-to-the-decoders-of-its-file.md).
