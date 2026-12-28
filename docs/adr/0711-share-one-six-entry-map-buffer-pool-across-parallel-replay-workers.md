---
status: accepted
date: 2026-12-28
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Share one six-entry MapBufferPool across parallel replay workers

## Context and Problem Statement

[ADR 0685](0685-bound-pass1-pattern-workers-and-replay-concurrency-for-second-memory-halving.md)
capped post-Pass-1 parallel pattern replay at three workers on 18 or more threads and left each
worker with its own `MapBufferPool` (`MAX_POOLED = 8` full-frame and `8` compact map buffers). At
1080p each full `MapPixel` buffer occupies `15.8` MiB (`2,073,600 x 8` bytes = `16.6` MB), so three
separate worker pools can retain up to `24` idle full-frame maps (`380` MiB) on top of the maps in
active use across concurrent stretches.

An earlier trial documented in
[Performance](../performance.md#pattern-replay-and-parallel-orchestration) shared one `MapBufferPool`
across workers while `Analyzer::trim_replay_spares` still called `self.map_pool.trim(max_spares)` at
every batch end. That mid-batch trim likely allowed one worker finishing a batch to evict warm
`15.8` MiB maps while sibling workers still needed them, adding `+1.68 M` (`+5.02%`) minor page
faults on 3-worker runs and regressing user time on earlier 2-worker runs.

How should parallel pattern replay bound pooled `MapPixel` buffers across concurrent workers so
replay peak resident memory drops toward the `4.13` GiB full-film goal without mid-batch eviction
churn?

## Decision Drivers

* Lower parallel replay peak RSS on 1080p all-six feature-film workloads without raising peak RSS
  in the small parallel pass (`--memory 4.1GB`).
* Preserve bit-exact JSON, HTML and text reports and identical exit codes across all rule sets and
  thread counts.
* Keep CPU work and minor page-fault growth small so replay elapsed time stays within budget.
* Remain effective whether replay workers measure 4-frame batches (as in
  [ADR 0685](0685-bound-pass1-pattern-workers-and-replay-concurrency-for-second-memory-halving.md))
  or smaller 2-frame batches.

## Considered Options

* Share one 6-entry MapBufferPool across parallel replay workers without mid-batch trimming
* Share one 8-entry MapBufferPool across parallel replay workers with mid-batch trim to 4
* Keep one private 8-entry MapBufferPool per replay worker

## Decision Outcome

Chosen option: "Share one 6-entry MapBufferPool across parallel replay workers without mid-batch trimming",
because it cut 1080p peak RSS on the 580-second *Dominion* passage (all six rule sets, 24 threads,
3 workers with 4-frame batches) by `194` MiB on the mean (`278` MiB on the highest of three rounds)
while adding only `+1.23%` minor page faults and keeping CPU work within measurement noise, without
raising `VmHWM` in the small parallel pass (`4.1GB`, 2 workers with 4-frame batches).

This narrows
[ADR 0685](0685-bound-pass1-pattern-workers-and-replay-concurrency-for-second-memory-halving.md),
which previously gave each parallel replay worker its own 8-entry `MapBufferPool`.

1. `replay_stretches_parallel` in `crates/seizurecheck-core/src/analysis/replay.rs` allocates one
   `Arc<MapBufferPool>` constructed with `MapBufferPool::with_cap(SHARED_REPLAY_MAP_POOL_CAP)`
   where `SHARED_REPLAY_MAP_POOL_CAP = 6`, and binds every worker's fresh replay `Analyzer` and its
   `PatternDetector`s to that shared pool (dropping `map_pool` from `RecycledReplayScratch`).
2. `Analyzer::trim_replay_spares` in `crates/seizurecheck-core/src/analysis.rs` trims only
   per-photometry luminance spares (`luminance.spares` and `lum_q_spares`) and leaves `map_pool`
   governed by its own capacity bound so one worker's batch end cannot evict warm maps that sibling
   workers are about to reuse. Sequential window replay (`replay.rs`) continues to call
   `run.analyzer.map_pool.trim(2)` explicitly.
3. The pool keeps at most six idle full-frame maps (`95` MiB at 1080p) and six compact maps. The size
   comes from the measurements below, not from a count: more maps than that can be in use at once,
   because every frame of a batch takes some. An empty pool allocates and a full one frees the
   buffer, so no worker waits for a map.

### Consequences

* Good, because in three warmed alternating pairs on the 580-second *Dominion* passage (all six
  rule sets, 24 threads on 16 reserved processors, musl + mimalloc 3.7.2,
  `MIMALLOC_ARENA_PURGE_MULT=0`, `--memory 20GB`, 3 replay workers with 4-frame batches, equal
  8+8+8 replay pools), peak RSS (`VmHWM`) fell from `4,731.2` MiB mean (`4,860.3` MiB max) to
  `4,537.1` MiB mean (`4,582.1` MiB max), a reduction of `194.1 +/- 64.8` MiB mean (`-278.2` MiB
  max). One candidate run swapped out `88.5` MiB under concurrent machine load; conservatively
  adding 100% of that swap back still gives `-164.6` MiB mean and `-278.2` MiB max, with `0` KiB
  swap on the other five runs. Sampled replay peak fell by `168.0 +/- 44.2` MiB mean (`-204.0` MiB
  max), and Pass-1 peak was unchanged (`3,855.3` vs `3,841.0` MiB).
* Good, because removing mid-batch `map_pool.trim` kept minor page-fault growth to `+0.43 M`
  (`+1.23%`, `34.93 M -> 35.36 M`), compared to `+1.68 M` (`+5.02%`) with an 8-entry shared pool
  trimmed mid-batch to 4. Total CPU time at `20GB` was `2,298.4` core-s (`2,202.9` s user, `95.4` s
  system) against `2,276.8` core-s (`2,182.7` s user, `94.1` s system) on the base
  (`+21.6 +/- 19.0` core-s, `+0.96% +/- 0.84%` SE; pairs `+57.3`, `+15.0`, `-7.5` core-s).
* Good, because all 10 paired passage runs (`6` at `20GB`, `4` at `4.1GB`) exited `1` and produced
  byte-identical JSON and HTML reports.
* Neutral, because in two alternating pairs on the same passage with `--memory 4.1GB` (small
  parallel pass, 2 replay workers with 4-frame batches), `VmHWM` did not rise (`3,440.2` MiB mean,
  `3,467.5` MiB max on base against `3,397.3` MiB mean, `3,447.6` MiB max on candidate, `0` KiB
  swap on both candidate runs), while one base run swapped out `362.5` MiB and sampled replay peak
  was `3,311.5` MiB mean (`3,401` MiB max) against `3,300.5` MiB mean (`3,352` MiB max) on base;
  CPU time was `2,352.3` core-s (`2,267.8` s user, `84.5` s system) against `2,345.9` core-s
  (`2,261.8` s user, `84.1` s system, `+0.27% +/- 0.44%` SE).
* Neutral, because the passage pairs ran beside other background work on the machine so elapsed
  wall-time measurements were not isolated; quiet full-film timing runs separately.
* Neutral, because the paired comparison above used 4-frame replay batches; with 2-frame batches in
  a combined trial build on the same 580-second passage (and on a full-film trial run), the shared
  6-entry pool remained enabled while replay peak fell to `4,124` MiB on the passage and `4,217`
  MiB on the full film.

### Confirmation

* `cargo test -p seizurecheck-core --lib -- pattern::detector::tests::map_buffer_pool_respects_cap analysis::tests::trim_replay_spares_preserves_shared_map_pool_entries`
  verifies that `MapBufferPool::with_cap(6)` bounds both full and compact maps to 6 entries and
  that `Analyzer::trim_replay_spares` does not evict shared map-pool entries (the latter fails
  without this change).
* All 10 paired passage runs on the 580-second *Dominion* excerpt produced exit code `1` and byte-identical JSON
  and HTML reports. Hosted report parity (GitHub Actions run `52213361862`, `--memory 32GB`, fresh output files,
  checking exit code, text, JSON and HTML) confirmed zero differences against
  [state 10](../performance.md#states-of-the-code-between-070-and-100), which lacks this change, across all
  1,028 test videos (`420` exit 0, `188` exit 1, `420` exit 2) and all 17 public clips (`10` exit 0, `7` exit 1)
  on 1, 4 and 24 threads (and identical results across thread counts).

## Pros and Cons of the Options

### Share one 6-entry MapBufferPool across parallel replay workers without mid-batch trimming

Shares one `MapBufferPool::with_cap(6)` across all parallel replay workers and stops calling
`self.map_pool.trim(max_spares)` inside `Analyzer::trim_replay_spares`.

* Good, because it cuts 1080p 3-worker replay peak RSS by `194` MiB mean (`278` MiB max) without
  raising `VmHWM` in the 2-worker small parallel pass.
* Good, because sibling workers no longer evict each other's warm `15.8` MiB maps at batch
  boundaries, keeping minor page-fault growth to `+1.23%`.
* Bad, because concurrent workers contend briefly on the shared `Mutex` when checking out and
  returning maps, though each map covers a full 2M-pixel frame scan so lock frequency is low.

### Share one 8-entry MapBufferPool across parallel replay workers with mid-batch trim to 4

Shares one `MapBufferPool::with_cap(8)` while leaving `self.map_pool.trim(max_spares)` active
inside `Analyzer::trim_replay_spares`.

* Good, because it also lowers replay peak RSS (`-290` to `-410` MiB in earlier 3-worker tests).
* Bad, because mid-batch trimming from one worker's batch end can evict warm `15.8` MiB maps while
  sibling workers are mid-batch, adding `+1.68 M` (`+5.02%`) minor page faults and wider replay
  time variance.

### Keep one private 8-entry MapBufferPool per replay worker

Retains the per-worker `MapBufferPool` from
[ADR 0685](0685-bound-pass1-pattern-workers-and-replay-concurrency-for-second-memory-halving.md).

* Good, because workers never share a map-pool mutex.
* Bad, because three workers can hoard up to `24` idle `15.8` MiB full maps (`380` MiB) across
  their private pools, pushing the 24-thread all-six film replay above the `4.13` GiB target.

## More Information

* Paired measurements and rejected replay map-pool experiments (`shmap8-trim` and per-frame
  `spare_map` eviction) are recorded in [Performance](../performance.md).
* Related records:
  [ADR 0404](0404-parallel-pattern-replay-with-shared-grey-planes-and-lpt-scheduling.md),
  [ADR 0642](0642-bound-feature-film-memory-with-disk-spilled-stills-bitsliced-maps-and-allocator-tuning.md),
  [ADR 0678](0678-replay-workers-get-equal-pools-when-smaller-ones-cannot-measure-two-models-at-once.md),
  [ADR 0685](0685-bound-pass1-pattern-workers-and-replay-concurrency-for-second-memory-halving.md).
