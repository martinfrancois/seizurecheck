---
status: accepted
date: 2026-12-25
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Bound feature-film memory with disk-spilled stills, bit-sliced flash maps, shared replay pools and allocator tuning

Narrowed by [ADR 0605](0605-the-pictures-of-the-report-leave-a-full-disk.md): when the disk has no
room for the pictures and the reports, the pictures go into memory, and all of them wait in one
file.

Narrowed by [ADR 0608](0608-the-map-of-the-flashes-adds-up-the-runs-the-count-starts.md): the flash
maps read which runs start from the count and hold nothing for a pixel. `BandRuns`, `BitSlicedBlock` and
the tests of their footprint in points 2 and 5 are gone with that memory.

Narrowed by [ADR 0672](0672-the-pictures-of-the-html-report-are-encoded-ahead-of-the-writer.md): on more
than one thread, helpers read and encode whole pictures, and at most two of them wait in memory for each
helper ([ADR 0677](0677-the-pictures-of-the-html-report-are-read-side-by-side.md)). The 48 KiB chunks of
point 1 are for the pictures the writer reads itself.

Narrowed by [ADR 0685](0685-bound-pass1-pattern-workers-and-replay-concurrency-for-second-memory-halving.md):
the second memory reduction tightens `REPLAY_FRAMES_AHEAD` (`16 -> 8`), `GREY_CODE_POOL_MAX`
(`24 -> 12`), `lum_q_spares` (`64 -> 20`, paired with early `lum_q` return on proven-clean Pass-1
frames via `BoundPlane::OracleOnly`), bounds `AsyncPatternBounds` `max_in_flight` (`48..=80` frames)
by a `512 MiB` retained-luminance ceiling, sets the frames of a replay batch (`clamp(4, 12)` at
1080p and `clamp(4, 8)` above 1080p -> `4`), lowers glibc `M_MMAP_THRESHOLD` (`1 MiB -> 256 KiB`),
and adds phase-boundary and idle-buffer release.

Narrowed by [ADR 0701](0701-blocks-from-128-kib-get-a-mapping-of-their-own.md): `M_MMAP_THRESHOLD` is
128 KiB and `M_TRIM_THRESHOLD` is no longer set.

Narrowed by [ADR 0684](0684-the-queues-of-the-first-pass-hold-one-batch.md): `FRAMES_AHEAD_LARGE` is gone, so the
decoder is at most 8 frames ahead, and `PARALLEL_QUEUE_LARGE` is 24.

Narrowed by [ADR 0710](0710-the-replay-measures-two-frames-at-a-time.md): a replay batch holds 2 frames.

## Context and Problem Statement

After the version 0.6.0 report and flash-map additions, checking the full two-hour 1080p *Dominion*
file (`179,995` frames at 25 fps, H.264 SDR BT.709 4:2:0, all six rule sets, `--threads 24`, JSON
and HTML reports enabled) peaked at 20.42 GiB RSS (`21,409,356` KiB) plus 6.30 GiB swap
(`26.67` GiB total anonymous memory, 462,509 major page faults, 21m59.49s wall time) on a 24-core,
30 GiB Linux machine.

Four sources accounted for almost the entire footprint:

1. **In-memory base64 stills during Pass 1, replay and HTML rendering:** `seizurecheck-cli` held up
   to 4 GiB of base64-encoded PNG `data:` URIs in `PictureStore` while the 5.51 GB HTML report was
   being built.
2. **Heap-fragmented flash-map history and oversized spare pools:** `flash::map::Tally` allocated a
   `Vec<(FrameNumber, u64)>` per 64-pixel block across every band, and Pass-1 / replay pools
   (`FRAMES_AHEAD_LARGE`, `PARALLEL_QUEUE_LARGE`, `REPLAY_FRAMES_AHEAD`, `PlanePool`,
   `MapBufferPool`, `GreyCodePool`, `lum_q_spares`, `History::spares`, `AsyncPatternBounds`)
   retained multi-gigabyte working sets.
3. **Duplicated parallel pattern replay working sets:** `replay_parallel` kept separate per-worker
   `ReplayBatchWorkerScratch` pools (each up to `total_threads` entries), pre-allocated per-frame
   `lum_q` buffers in `PreparedReplayBatch` / `returned_lum_q`, sized `current_batch_cap` to
   `2 * threads` (up to 24 frames per pipelined batch), and kept each worker's previous `Analyzer`
   alive between stretches.
4. **glibc per-thread arena retention across phases:** glibc's dynamic `M_MMAP_THRESHOLD` ramp-up
   (up to 32 MiB) pinned freed 4 to 16 MiB frame, luminance and map buffers inside up to 77
   worker-thread arenas across Pass 1, `replay_recent_arc`, `replay_parallel` and report rendering.

How should seizurecheck cut peak RSS on the full 1080p all-six *Dominion* run by at least half
without changing any verdict, JSON byte or HTML byte, without slowing the analysis, and without
making CI considerably longer?

## Decision Drivers

* Cut full 1080p all-six *Dominion* peak RSS by at least 50% (to `<= 10.21` GiB) and eliminate
  swap thrashing on 30 GiB machines.
* Preserve bit-exact JSON and HTML report parity and identical exit codes across every rule set.
* Keep `seizurecheck-core` free of `unsafe` code (`#![forbid(unsafe_code)]`) and keep deterministic
  verdict modules free of floating-point arithmetic.
* Avoid regressing wall-clock or CPU time on *Dominion* or on `cargo xtask benchmark`.
* Guard the memory reduction in CI without materially extending CI wall time.

## Considered Options

* Combined four-part reduction: disk-backed streaming still spill, per-block bit-sliced flash maps,
  unified bounded replay and pipeline pools, and glibc allocator tuning (`mallopt` and
  phase-boundary `malloc_trim`), guarded by `film_speed` peak-RSS checks and fast unit tests
* Lower thread concurrency or drop parallel pattern replay on 1080p films
* Replace the global allocator with a third-party crate (`jemalloc` or `mimalloc`)

## Decision Outcome

Chosen option: "Combined four-part reduction: disk-backed streaming still spill, per-block
bit-sliced flash maps, unified bounded replay and pipeline pools, and glibc allocator tuning
(`mallopt` and phase-boundary `malloc_trim`), guarded by `film_speed` peak-RSS checks and fast unit
tests", because it cuts full 1080p all-six *Dominion* peak RSS by 59.5% (`20.42` GiB to `8.27` GiB,
and `26.67` GiB to `8.27` GiB including swap, with zero swap), improves wall time (`21m59s` to
`21m01s`) and CPU time (`23,502` to `22,828` core-s), preserves bit-exact JSON and HTML output,
adds no new crate dependencies and adds negligible CI time.

1. **Disk-backed streaming stills (`seizurecheck-report`, `seizurecheck-cli`):**
   `StillData` supports raw PNG bytes from a file (a `PngSource`) that stream base64 directly into
   the HTML writer in 48 KiB chunks via `Report::html_writer_with_still_data`. `Pictures` writes
   raw PNG bytes into an anonymous temporary file placed in the HTML output directory when one is
   given (avoiding RAM-backed `tmpfs` `/tmp` on Linux), falling back to `/var/tmp` on Unix, then
   `std::env::temp_dir()`, and finally in-memory raw PNG bytes if no writable temporary directory is
   available.
2. **Per-block bit-sliced flash maps (`seizurecheck-core`):**
   `flash::map::BandRuns` stores per-64-pixel block last-transition offsets relative to each block's
   own `epoch` (`BitSlicedBlock`, 80 bytes per 64 pixels, zero per-block heap allocations), with
   lossless promotion to exact 32-bit packed entries when a counting window spans more than 254
   frames. Keeping `epoch` per block rather than per band makes tile-outer / frame-inner batching
   in `batch_all6` independent across tiles.
3. **Bounded queues, spare pools and shared replay scratch (`seizurecheck-core`,
   `seizurecheck-cli`):**
   - `replay_parallel` shares one `shared_worker_pool` across Phase 0 and all Phase-1 replay
     workers instead of allocating separate per-worker pools, trims cold fallback scratch on return
     (`ReplayBatchWorkerScratch::trim_cold`), reuses worker `lum_q`/`witness_lum_q_b` buffers in
     place of `PreparedReplayBatch` / `returned_lum_q`, bounds multi-worker 1080p `current_batch_cap`
     to `threads.clamp(4, 12)` and `spare_cap` to `current_batch_cap.min(12)`, and drops each
     stretch's `Analyzer` immediately after extracting `RecycledReplayScratch`.
   - Pass-1 / replay queues and spare pools are bounded (`FRAMES_AHEAD_LARGE = 32`,
     `PARALLEL_QUEUE_LARGE = 48`, `REPLAY_FRAMES_AHEAD = 16`, `PlanePool::MAX_CACHED = 48`,
     `MapBufferPool::MAX_POOLED = 8`, `GREY_CODE_POOL_MAX = 24`, `lum_q_spares <= 64`,
     `History::spares <= 16`, `AsyncPatternBounds` `max_in_flight = (max_concurrent * 8).clamp(48, 80)`
     and `MAX_BURST_IDLE = 2`), and `Counter::enable_or_convert_bitsliced` drops old vector
     capacities instead of `.clear()`.
   - `ParallelAnalyzer::release_pass1_flash_buffers` releases dead Pass-1 flash and batch state
     before `replay_recent_arc`.
4. **glibc allocator configuration and phase-boundary trimming (`seizurecheck-cli`):**
   On Linux glibc targets only, `memory::configure_allocator` calls `mallopt(M_MMAP_THRESHOLD, 1 MiB)`
   and `mallopt(M_TRIM_THRESHOLD, 128 KiB)` once so multi-megabyte buffers bypass per-thread arenas
   via `mmap`/`munmap` instead of triggering glibc's 32 MiB ramp-up, and `memory::reclaim_heap`
   calls `malloc_trim(0)` after `release_pass1_flash_buffers`, `release_pass1_buffers_if_ready`,
   and `file_read.finish`. `seizurecheck-core` remains `#![forbid(unsafe_code)]`.
5. **Zero-extra-time CI memory regression guard (`film_speed`, `xtask/src/benchmark.rs`,
   `docs/performance-baseline.toml`, unit tests):**
   `film_speed` resets and reports Linux `VmHWM` peak memory alongside its existing timing line,
   and `cargo xtask benchmark` checks both relative peak RSS (`<= 115%` of base, when base reports
   `VmHWM`) and absolute ceilings (`film_all6_max_peak_kib = 3300000`,
   `film_ofcom_max_peak_kib = 2150000`) in `docs/performance-baseline.toml`. The pinned speed
   baseline `commit` (`6643b6bf`) and ADR 0405's 15-minute update rule remain unchanged; the
   memory ceilings hold `head` even if an older speed baseline reports no `VmHWM`, and the
   comparison ends with an error on Linux when `head` reports none. The programs that measure the
   pinned baseline
   ([ADR 0604](0604-the-pinned-baseline-is-measured-with-programs-written-for-it.md)) report none,
   so the relative limit counts for another base only, such as the `main` a pull request starts
   from (`cargo xtask benchmark --base main --suite film`). Because
   4-thread `film_speed` includes 1.49 GiB of pre-built input frames and excludes CLI stills and
   glibc `mallopt`, the absolute ceilings sit ~15% above the post-ADR-0642 `film_speed` readings
   (2801 MiB all six, 1806 MiB Ofcom) to catch core-analysis memory growth of more than about 10%
   beyond `v0.6.0` (and ~15% above post-ADR-0642) without flaking across runner glibc versions,
   while fast unit tests in `ci/run` guard disk-spilled still streaming, the `BitSlicedBlock`
   1080p (`<= 3 MiB`) and `Wide` (`<= 8 MiB`) footprints, both `trim_cold` functions,
   `MapBufferPool::MAX_POOLED`, `max_in_flight`, and the CLI look-ahead and queue capacities; the
   allocator tuning has a smoke test, and the full *Dominion* measurement confirms its effect.

### Consequences

* Good, because full 1080p all-six *Dominion* peak RSS falls from 20.42 GiB (plus 6.30 GiB swap)
  to 8.27 GiB (zero swap), HTML streaming stays under 1 GiB even for a 5.51 GB report, and both
  wall and CPU time improve.
* Good, because the peak-RSS regression check piggybacks on the existing `film_speed` benchmark
  workflow and adds virtually no CI runtime.
* Bad, because spilling raw PNG stills requires temporary disk space roughly equal to 75% of the
  HTML report size in the output directory (or `/var/tmp`) while the command runs, deleted
  automatically on drop.
* Bad, because `M_MMAP_THRESHOLD = 1 MiB` increases minor page faults and Linux kernel time on
  unpooled multi-megabyte allocations (`+15 s` sys time on full *Dominion*, more than offset by
  `-690 s` user time).
* Neutral, because allocator tuning is isolated to `seizurecheck-cli` on Linux glibc and degrades
  to a no-op on macOS, Windows and musl targets while all structural reductions apply everywhere.

### Confirmation

* `cargo test -p seizurecheck-core --lib -- flash::map::tests pattern::detector::tests::replay_batch_worker_scratch_trim_cold pattern::detector::bounds::tests::prescan_scratch_trim_cold`
* `cargo test -p seizurecheck-report -p seizurecheck-cli -p xtask`
* `cargo xtask benchmark --against-baseline --suite film` and `.github/workflows/benchmark.yml`
* Full 1080p *Dominion* before/after measurements and byte-exact JSON/HTML SHA-256 verification
  recorded in `docs/performance.md`.

## Pros and Cons of the Options

### Combined four-part reduction: disk-backed streaming still spill, per-block bit-sliced flash maps, unified bounded replay and pipeline pools, and glibc allocator tuning (`mallopt` and phase-boundary `malloc_trim`), guarded by `film_speed` peak-RSS checks and fast unit tests

Addresses each verified memory bottleneck directly in the crate that owns it without sacrificing
parallelism or adding external allocator dependencies.

* Good, because peak RSS drops by 59.5% with faster wall and CPU times and bit-exact report parity.
* Good, because `seizurecheck-core` stays `#![forbid(unsafe_code)]` and `Cargo.lock` gains no
  native C allocator crate.
* Bad, because it spans report streaming, CLI still caching, core pools/maps and Linux glibc
  allocator tuning.

### Lower thread concurrency or drop parallel pattern replay on 1080p films

Reduces memory by running fewer workers or disabling `replay_parallel`.

* Good, because fewer concurrent workers hold fewer live buffers.
* Bad, because it slows full-film analysis instead of keeping or improving wall time (paired
  measurements on a shared host improved from 21m59.49s at `v0.6.0` to 21m00.64s, and `film_speed`
  improved to 98.2% all six / 98.1% Ofcom against `v0.6.0` `b3ac06d2`) and moves away from the
  15-minute budget of ADR 0404 and ADR 0405.

### Replace the global allocator with a third-party crate (`jemalloc` or `mimalloc`)

Swaps the system allocator globally via `#[global_allocator]` to reduce Linux arena fragmentation.

* Good, because a modern slab allocator often returns freed pages more aggressively than glibc.
* Bad, because it adds a large native C dependency, licensing and cross-platform build risk across
  Linux musl, macOS and Windows without solving the 4+ GiB still cache, flash-map allocations or
  duplicated replay scratch pools.

## More Information

* Full *Dominion* measurements, per-phase RSS breakdowns and unsuccessful/rejected memory
  experiments are documented in [Performance](../performance.md).
* Related records:
  [ADR 0404](0404-parallel-pattern-replay-with-shared-grey-planes-and-lpt-scheduling.md),
  [ADR 0405](0405-guard-feature-film-speed-against-a-pinned-baseline-in-ci.md),
  [ADR 0572](0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md),
  [ADR 0591](0591-a-map-adds-up-the-counted-transitions-of-each-part-of-the-picture.md).
