# Performance

How fast the analysis runs and how much memory it holds, how to measure it, and the figures of the
latest measurement. [ADR 0018](adr/0018-cpu-only-and-a-benchmark-instead-of-a-speed-target.md)
says why seizurecheck has a benchmark instead of a speed target.
[ADR 0693](adr/0693-a-two-hour-film-takes-less-than-16-minutes-with-all-six-rule-sets.md)
says how long a two-hour film may take in version 1.0.0, and
[the final figures](#full-dominion-at-version-100) how long it takes.

A command that a measurement ran is given as it was run. From version 0.6.0 to 0.7.1 the identifiers
of the rule sets had no edition, so its `--rule-set ofcom` is `--rule-set ofcom-2017` today
([ADR 0731](adr/0731-an-identifier-of-a-rule-set-names-one-edition-and-never-moves.md)).

## How to measure

The `analysis_speed` example of `seizurecheck-core` analyses generated frames and prints, per run, the
time per frame, the frames per second that time allows, how many rule sets failed, and the most
memory the process held during the run. Build it in release mode, in the CI container so that the
compiler is the pinned one:

```sh
ci/run cargo build --release -p seizurecheck-core --example analysis_speed
ci/run /var/cache/seizurecheck/target/release/examples/analysis_speed "all six" --content sRGB --frames 60 --repeat 3
```

With no option it runs 17 pairs of a content and a selection of rule sets, each on every picture,
at 1920 by 1080 pixels. The options narrow that, and a name that matches nothing stops the example
with a message:

| Option | What it does |
| --- | --- |
| a selection name, such as `"all six"` or `"NHK/JBA"` | only that selection of rule sets |
| `--content <name>` | only that content: `sRGB`, `SDR video`, `SDR video 10 bit`, `PQ 10 bit` or `HLG 10 bit` |
| `--picture <name>` | only that picture: `still`, `flashing`, `flashing red`, `noise` or `pan` |
| `--size 2160p` | frames of 3840 by 2160 pixels |
| `--frames <n>` | `n` frames per run instead of 150, at least 1 |
| `--repeat <n>` | each run `n` times, printing the fastest |
| `--threads <n>` | the analysis on `n` threads instead of the calling thread alone |

The time per frame leaves out the time to draw the generated frame, so it is the analysis alone.
The peak memory is the process's peak resident set as Linux reports it, in KiB (printed as `kB`),
reset before each line. It includes the frame being analysed. The tables below give it in MiB, and
in bytes per pixel of the frame.

The pictures, from `seizurecheck-testgen`'s `workload` module:

- still: one grey in every frame, so no transition;
- flashing: black and white frames in turn, so every pixel has a transition in every frame;
- flashing red: black and saturated red frames in turn, so every pixel also has a red transition;
- noise: new random code values in every frame;
- pan: squares of random greys that move sideways by 4 pixels a frame, the closest of the five to
  ordinary footage.

sRGB content is packed R'G'B' as an image decodes to. The other contents are narrow-range 4:2:0
Y'CbCr as a video decodes to, and include the conversion to R'G'B'.

To compare two builds, measure them one after the other on the same machine, with the same
options, and note the load average before and after. Other work on the machine slows a run down
and never speeds it up, so the fastest of several runs is the closest to the true figure.

A change that only joins copied code should cost nothing, and a busy machine hides a loss of a few
percent. Such a change is judged by the number of instructions, which other work on the machine
doesn't change. Build the examples `film_speed` and `analysis_speed` on both revisions, run each
under `valgrind --tool=callgrind` with the same options, and compare the `Collected` lines. A step may
cost at most 1% more instructions. The count leaves out waiting for memory, so a change of the memory
layout or of the threads still needs its time measured. `film_speed` needs at least 240 frames.

The commits of #734 that joined the ways of the batches, the replay and the flash counting, on
25 December 2026:

| Workload | Instructions before | After | Difference |
| --- | ---: | ---: | ---: |
| `film_speed "all six" --frames 240 --threads 4` | 218,935,075,729 | 219,030,100,548 | +0.04% |
| `film_speed Ofcom --frames 240 --threads 4` | 152,173,989,195 | 152,231,540,566 | +0.04% |
| `analysis_speed "all six" --content "SDR video" --picture "flashing red" --frames 24` | 177,871,896,888 | 177,341,572,152 | -0.30% |
| the same with `--picture pan` | 172,583,952,361 | 172,642,768,575 | +0.03% |
| the same with `--picture flashing` | 64,115,183,838 | 64,146,255,352 | +0.05% |

Release builds compile `seizurecheck-core` and `seizurecheck-decode` as one codegen unit each. With the
default of 16, a change that only moves code inside a crate can change what the compiler inlines
elsewhere in it, and with that the figures of a build:
[ADR 0311](adr/0311-the-core-crate-is-built-as-one-codegen-unit-in-release-builds.md) and
[ADR 0184](adr/0184-the-decode-crate-is-built-as-one-codegen-unit-in-release-builds.md).

The `pattern_speed` example measures the pattern check of ITU-R BT.1702-3 on the frames of the
cost table in the [pattern model](architecture/pattern-model.md#cost), each as a still picture at
1920 by 1080. It analyses each frame with the pattern rule and without it, and prints the time
per frame with the rule, the pattern check's part of it, and the memory the pattern check adds,
in MiB:

```sh
ci/run cargo build --release -p seizurecheck-core --example pattern_speed
ci/run /var/cache/seizurecheck/target/release/examples/pattern_speed --picture "binary noise per pixel" --repeat 3
```

It takes `--frames`, `--repeat` and `--threads` as `analysis_speed` does, 60 frames by default, and
`--picture <name>` with the name of a frame of the table: `uniform grey`,
`stripes, period 20 pixels`, `stripes at 30 degrees, period 5 pixels`,
`checkerboard, squares of 8 pixels`, `text-like blocks` or `binary noise per pixel`.

## Benchmark

`cargo xtask benchmark` guards core-analysis throughput and Linux peak RSS for both the 1080p25
feature-film fast paths (`film_speed`) and the core microbenchmarks (`analysis_speed` and
`pattern_speed`) against the pinned reference commit in `docs/performance-baseline.toml`
(currently [6643b6bf](https://github.com/martinfrancois/seizurecheck/commit/6643b6bfccc817b0e73c6d04fe9c36ad2356a53b),
where full 1080p *Dominion* ran in 14m53.78s under all six rule sets and 12m05.83s under Ofcom
Annex 1, plus `film_speed` peak-RSS ceilings calibrated ~15% above measured Linux `VmHWM` on
`film_speed --threads 4` after
[ADR 0642](adr/0642-bound-feature-film-memory-with-disk-spilled-stills-bitsliced-maps-and-allocator-tuning.md)).
The comparison ends with an error on Linux when the head prints no peak for a ceiling to hold. The
programs of the pinned baseline print none, so the limit of `115%` of the base's peak counts only for
another base, given with `--base` or as a directory.
`film_speed` exercises `ParallelAnalyzer` on pre-built frames in memory and excludes FFmpeg decoding,
report I/O and >4-thread CLI replay-window heuristics; those invariants are guarded separately by
unit and integration tests in `ci/run`.
[ADR 0127](adr/0127-the-benchmark-fails-when-the-head-takes-a-quarter-longer-than-the-base.md),
[ADR 0405](adr/0405-guard-feature-film-speed-against-a-pinned-baseline-in-ci.md) and
[ADR 0642](adr/0642-bound-feature-film-memory-with-disk-spilled-stills-bitsliced-maps-and-allocator-tuning.md)
record the design and thresholds.

After one untimed warmup pass on `film_speed`, each measurement runs 3 complete balanced ABBA blocks
(`base`, `head`, `head`, `base` per block) on the same machine and takes the median block ratio
`(head₁ + head₂) / (base₁ + base₂)`, cancelling systematic first-slot or second-slot order bias. Any
measurement that exceeds its budget after 3 blocks automatically runs 2 additional complete ABBA
confirmation blocks (5 balanced blocks total) before failing. Both local and hosted comparisons
measure the baseline with the examples of the commit that `programs` names in
`docs/performance-baseline.toml`, which were written for its interface, and the head with its own.
They end with an error when the SHA3-256 digests of the pictures differ
([ADR 0604](adr/0604-the-pinned-baseline-is-measured-with-programs-written-for-it.md)).
Microbenchmark thread counts (`1 and 4`) are capped by the machine's available processors;
`film_speed` always runs on at least 4 threads so `ParallelAnalyzer`'s bounded and parallel replay
fast path stays active.

| Example | What it analyses | Threads | Frames | Slowdown limit |
| --- | --- | ---: | ---: | ---: |
| `film_speed` | all six rule sets, 1080p25 `PlanarYCbCr8` natural pan + active flash/red + stripe replay (`ParallelAnalyzer`) | 4 | 240 | `<= 105%` |
| `film_speed` | Ofcom Annex 1, 1080p25 `PlanarYCbCr8` natural pan + active flash/red + stripe replay (`ParallelAnalyzer`) | 4 | 240 | `<= 115%` |
| `analysis_speed` | all six rule sets, sRGB, still | 1 and 4 | 30 | `<= 125%` |
| `analysis_speed` | all six rule sets, sRGB, flashing | 1 | 30 | `<= 125%` |
| `analysis_speed` | all six rule sets, SDR video, pan | 1 and 4 | 30 | `<= 125%` |
| `analysis_speed` | all six rule sets, PQ 10 bit, flashing red | 1 | 30 | `<= 125%` |
| `pattern_speed` | uniform grey (total time with pattern check) | 1 | 30 | `<= 125%` |
| `pattern_speed` | stripes, period 20 pixels (pattern check delta) | 1 | 30 | `<= 125%` |
| `pattern_speed` | binary noise per pixel (pattern check delta) | 1 and 4 | 30 | `<= 125%` |

The workflow `.github/workflows/benchmark.yml` runs this gate automatically on pull requests and
pushes to `main` that touch analysis, testgen, benchmark or toolchain paths, on a nightly schedule,
and on demand via `gh workflow run benchmark.yml --ref <branch>`. Concurrency groups cancel
superseded runs for the same pull request or rapid back-to-back pushes to `main` so merges never
queue behind older benchmark runs.

Any contributor on Linux, macOS or Windows can run the exact same check locally without needing
*Dominion* or a 24-core machine:

```sh
cargo xtask benchmark --against-baseline               # film gates + all microbenchmarks
cargo xtask benchmark --against-baseline --suite film  # fast feature-film gates only
```

`--against-baseline` checks out the pinned commit from `docs/performance-baseline.toml` in a
temporary detached worktree, puts the examples named for it there, builds the release examples of
both, runs the balanced ABBA comparison, and removes the worktree. Two pre-built example directories
can still be compared directly with `cargo xtask benchmark <base_dir> <head_dir> [--suite all|film]`.

What Rust takes on the frames of the pattern model's cost table, `pattern_speed` with the pattern
check on bands, each frame as a still picture at 1920 by 1080, the fastest of 3 runs of 60 frames,
in the CI container. Each figure is the pattern check's part of the time per frame, for one
detector of ITU-R BT.1702-3. Measured on 2026-11-19 at commit
`39a9146c2307314c48a58849421e0838a93e0836`, with a one-minute load average of
0.50 to 3.27, sampled every two seconds and before and after each invocation.
No full checks or other builds ran during measurement.

| Frame | 1 thread | 8 threads | Design's target, 1 thread |
| --- | --- | --- | --- |
| Uniform grey | 34.2 ms | 10.4 ms | 30 ms |
| Stripes, period 20 pixels | 84.6 ms | 17.5 ms | 100 ms |
| Stripes at 30 degrees, period 5 pixels | 98.2 ms | 20.0 ms |  |
| Checkerboard, squares of 8 pixels | 66.4 ms | 13.0 ms |  |
| Text-like blocks | 59.5 ms | 13.1 ms |  |
| Binary noise per pixel | 143.7 ms | 29.1 ms | 165 ms |

On one thread, the stripes and noise frames are below their design targets. The uniform frame
exceeds its 30 ms target. These targets are estimates, not specification requirements.

The example also reports differences between process peak resident memory readings. Those
readings include allocator retention from earlier pictures in the same process, so they do not
isolate the current detector's memory. This run does not replace the field-size estimates in the
[pattern model's cost section](architecture/pattern-model.md#cost).

### The whole command on a real clip

On Linux, a second comparison measures the program of the release archive against the same baseline:

```sh
export SEIZURECHECK_FOOTAGE=<directory for the clips>
cargo xtask benchmark --suite command --against-baseline
cargo xtask benchmark --suite command <base program> <head program>
```

It checks eight seconds of *Tears of Steel* with `--threads 24` and both reports, under all six rule
sets and under Ofcom alone. It has a limit for the time, for the processor time and for the
processor time of the busiest thread, or of the three busiest together under all six rule sets. The
last one shows a loss that the other threads hide by waiting. The table also shows the busiest thread
under all six rule sets without a limit: look at it for a loss in a single thread. The first run
downloads the clip, 7 MB. `.github/workflows/command-speed.yml` runs it for pull requests and
pushes to `main` that change the program, its build or this comparison, and every night
([ADR 0607](adr/0607-the-speed-check-also-measures-the-whole-command-on-a-real-clip.md)).

## Guards

A change that makes the analysis faster must leave every result as it is. Two tests pin the
results of all six rule sets as SHA3-256 digests:

- `crates/seizurecheck-core/tests/flash/result_digest.rs`, on Trace's test media at 30 frames per
  second in sRGB;
- `crates/seizurecheck-core/tests/flash/generated_digest.rs`, on generated frames that show the four
  pictures that change at once, in sRGB, SDR video at 8 and 10 bits, PQ and HLG, at 25,
  30,000/1,001, 30, 50, 60 and 144 frames per second, and with frames that come closer together in
  the middle.

The same file checks that each rule set finds alone what it finds together with the other five, so
that work the rule sets share can't change a result, and that every video it pins gives the same
analysis on 1, 2, 3 and 16 threads.

## Machine

The figures below were measured on an Intel Core Ultra 9 285 with 24 cores and 30 GB of memory,
shared with other work, in the CI container image with Rust 1.99.1. The analysis ran on one thread
where a table does not name more. Each figure at 1920 by 1080 is the fastest of 3 runs of 60 frames
at 30 frames per second, under all six rule sets, and each at 3840 by 2160 the fastest of 2. A load
average near or above 24 means other work took processors away from the runs, so those figures are
slower than the code. The date before each table is the day the commit that added its figures was
written; a figure is that of the code of its day, and a later change can move it.

## States of the code between 0.7.0 and 1.0.0

Many figures for version 1.0.0 were measured while its pull requests were still open. The states measured then are
not commits of `main`, which got the same changes in another order. So the figures name one of these states. Each
has the changes of the states above it too, and none was released. All days are in December 2026. Pull requests that
change only documentation, checks, the release or the lock file are left out from state 2 on. What states 6 to 8 have
besides [#1169](https://github.com/martinfrancois/seizurecheck/pull/1169) has no pull request of its own.

| State | Day | What it has beyond the state above |
| ---: | ---: | --- |
| 1 | 26 | Version 0.7.0 with the pull requests for version 1.0.0 up to [#1074](https://github.com/martinfrancois/seizurecheck/pull/1074) |
| 2 | 26 | [#1079](https://github.com/martinfrancois/seizurecheck/pull/1079) and [#1083](https://github.com/martinfrancois/seizurecheck/pull/1083) |
| 3 | 26 | [#1085](https://github.com/martinfrancois/seizurecheck/pull/1085), [#1091](https://github.com/martinfrancois/seizurecheck/pull/1091), [#1092](https://github.com/martinfrancois/seizurecheck/pull/1092), [#1093](https://github.com/martinfrancois/seizurecheck/pull/1093), [#1098](https://github.com/martinfrancois/seizurecheck/pull/1098) and [#1101](https://github.com/martinfrancois/seizurecheck/pull/1101), and an earlier form of [#1102](https://github.com/martinfrancois/seizurecheck/pull/1102) |
| 4 | 26 | [#1103](https://github.com/martinfrancois/seizurecheck/pull/1103) and [#1105](https://github.com/martinfrancois/seizurecheck/pull/1105) |
| 5 | 27 | Version 0.7.1 with [#1108](https://github.com/martinfrancois/seizurecheck/pull/1108), [#1102](https://github.com/martinfrancois/seizurecheck/pull/1102) as it is now, [#1111](https://github.com/martinfrancois/seizurecheck/pull/1111) and [#1113](https://github.com/martinfrancois/seizurecheck/pull/1113) |
| 6 | 27 | [#1169](https://github.com/martinfrancois/seizurecheck/pull/1169), which lowers the memory, and repairs after its review |
| 7 | 27 | More of these repairs, a longer queue and more workers for the pattern check again, and a replay in batches of 4 frames, with three workers from 18 threads on, also after the small parallel pass |
| 8 | 27 | Two workers for the replay after the small parallel pass, on any number of threads from 8 on |
| 9 | 27 | [#1115](https://github.com/martinfrancois/seizurecheck/pull/1115), [#1116](https://github.com/martinfrancois/seizurecheck/pull/1116), [#1149](https://github.com/martinfrancois/seizurecheck/pull/1149), [#1163](https://github.com/martinfrancois/seizurecheck/pull/1163), [#1164](https://github.com/martinfrancois/seizurecheck/pull/1164), [#1165](https://github.com/martinfrancois/seizurecheck/pull/1165), [#1166](https://github.com/martinfrancois/seizurecheck/pull/1166), [#1167](https://github.com/martinfrancois/seizurecheck/pull/1167), [#1170](https://github.com/martinfrancois/seizurecheck/pull/1170), [#1171](https://github.com/martinfrancois/seizurecheck/pull/1171), [#1172](https://github.com/martinfrancois/seizurecheck/pull/1172), [#1183](https://github.com/martinfrancois/seizurecheck/pull/1183), [#1184](https://github.com/martinfrancois/seizurecheck/pull/1184), [#1185](https://github.com/martinfrancois/seizurecheck/pull/1185) and [#1186](https://github.com/martinfrancois/seizurecheck/pull/1186) |
| 10 | 28 | [#1187](https://github.com/martinfrancois/seizurecheck/pull/1187), [#1188](https://github.com/martinfrancois/seizurecheck/pull/1188), [#1190](https://github.com/martinfrancois/seizurecheck/pull/1190), [#1191](https://github.com/martinfrancois/seizurecheck/pull/1191) and [#1193](https://github.com/martinfrancois/seizurecheck/pull/1193) |
| 11 | 28 | [#1194](https://github.com/martinfrancois/seizurecheck/pull/1194), [#1195](https://github.com/martinfrancois/seizurecheck/pull/1195), [#1196](https://github.com/martinfrancois/seizurecheck/pull/1196), [#1197](https://github.com/martinfrancois/seizurecheck/pull/1197), [#1198](https://github.com/martinfrancois/seizurecheck/pull/1198), [#1199](https://github.com/martinfrancois/seizurecheck/pull/1199), [#1201](https://github.com/martinfrancois/seizurecheck/pull/1201) and [#1202](https://github.com/martinfrancois/seizurecheck/pull/1202) |

## Figures

### Complete Tears of Steel with all six rules

The 720p reference file contains 17,620 frames at 24 fps, 1280 × 534. The film's
SHA3-256 is `3f205b2b9fcf73e1b41f8b78d3b9b0fe59432b8568b2c553be49448f1f43c3a5`.
Each run used the x86-64 Linux musl release build on the Intel Core Ultra 9 285,
all 24 CPUs and the default viewing condition. From an empty results directory:

```sh
seizurecheck --json report.json --html report.html /path/to/tears_of_steel_720p.mov
```

| Revision or configuration | Elapsed through report writing | Frames/s | Peak RSS | RAM available before launch | CPU idle over the preceding 30 s |
| --- | ---: | ---: | ---: | ---: | ---: |
| Release candidate of version 0.2.0 | 13m44.797s | 21.363 | 682.5 MiB | 24.78 GiB | 99.42% |
| Area bounds and retained stills, run 1 | 4m40.257s | 62.871 | 1387.5 MiB | 24.75 GiB | 99.12% |
| Area bounds and retained stills, run 2 | 4m41.252s | 62.648 | 1385.9 MiB | 24.79 GiB | 99.70% |

All three commands returned exit code 1 and all six rules reported failures. The complete
JSON matches the pinned report digest
`2d85b4ff77f98c08b5bc796d58cab5df1bee5ba1ff0666cbe45e49647ddd51f7`.
Background work used an estimated 0.18 CPU cores on average in the baseline
and zero in both runs of the new code. The JSON and HTML matched byte for byte after accounting for the release version printed in each report. The architecture and its fallback conditions are
recorded in [ADR 0385](adr/0385-bound-pattern-area-before-classifying-motion.md).

### Native 1080p feature film

The publisher's 1080p copy of *Dominion* (2018) contains 179,995 frames at
25 fps, or 1h59m59.8s of video. It uses H.264, progressive SDR BT.709 and
4:2:0 sampling. The MP4 is 4,603,402,821 bytes, SHA-256
`c8b26b838d869c274d66ae10c141ade54ea71622b8ed999b864ddc96b33e018c`.
The publisher licenses the film under CC BY 4.0.
[Publisher's download](https://dominionmovement.com/download),
[licence](https://www.dominionmovement.com/faq).

The unmodified CLI of [#660](https://github.com/martinfrancois/seizurecheck/pull/660), before `main` was merged into it,
requested JSON and HTML under all six rule sets. The 24- and eight-thread runs read the MP4 from a RAM-backed filesystem.
The four-thread run read the same bytes from a regular file with the OS page cache enabled. Available RAM was recorded
before each run. All three reached the one-hour cutoff without a final report. The projections
divide the full frame count by the measured throughput.

| Threads | Frames reached | Frames/s | Peak RSS | RAM available at start | Projected wall time |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 24 (default) | 36,961 | 10.27 | 3.69 GiB | 20.47 GiB | 4h52m |
| 8 | 30,416 | 8.45 | 2.21 GiB | 20.84 GiB | 5h55m |
| 4 | 18,247 | 5.07 | 2.20 GiB | 20.93 GiB | 9h52m |

Other processes used 4.66 CPU cores on average during the four-thread run. The CLI reached 10,803 frames in its first 30 minutes. Its full-hour rate includes contention from other work.

The 24-thread run restarted the file after its first short-pattern warning.
The eight- and four-thread runs used the detailed detector from the beginning.
[Full-feature benchmark](https://github.com/martinfrancois/seizurecheck/issues/584).

A native-resolution excerpt around that warning has 579 decoded frames. On
the same machine and settings, the earlier CLI took 53.026 s. Counting the
young pixels during the first pass took 32.207 s. Reusing each retained
picture's presence bits took 22.841 s with a peak RSS of 2.87 GiB. Both
complete reports matched byte for byte, including three short-pattern
warnings. A separate 532-frame scene took 22.843 s before and 22.813 s
after the change. These timings cover the excerpts.

The shared flash measurements and pattern bounds ran against four native
1080p excerpts totalling 2,175 frames, including JSON and HTML output. The
elapsed times below sum the four runs on the same Intel Core Ultra 9 285.

| Threads | Elapsed time | Frames/s | Peak RSS | Projected whole film |
| ---: | ---: | ---: | ---: | ---: |
| 8 | 125.333 s | 17.35 | 2.50 GiB | 2h53m |
| 4 | 178.583 s | 12.18 | 2.50 GiB | 4h06m |

Each excerpt produced the same exit code and byte-identical reports as the
detailed check. The 30-minute target requires 100 frames/s averaged over the
whole film. [ADR 0387](adr/0387-report-short-pattern-warnings-from-the-presence-map.md).

After the band-persistent all-six flash batching, 64-pixel bit-sliced counters,
quantized row-major pattern bounding, lazy whole-frame red-share certification
and parallel LPT pattern replay
([ADR 0401](adr/0401-all-six-band-persistent-batching-and-bit-sliced-counters.md),
[ADR 0402](adr/0402-quantized-row-major-pattern-bounding-and-compaction.md),
[ADR 0403](adr/0403-lazy-red-share-certification-for-whole-frame-cohorts.md) and
[ADR 0404](adr/0404-parallel-pattern-replay-with-shared-grey-planes-and-lpt-scheduling.md)),
the complete 179,995-frame 1080p copy of *Dominion* ran back-to-back on the same
Intel Core Ultra 9 285 (24 threads, release `x86_64-unknown-linux-gnu` build,
JSON and HTML output enabled, measured 2026-12-17):

| Rule sets | Elapsed through report writing | Frames/s | CPU time | Effective cores | Exit code |
| --- | ---: | ---: | ---: | ---: | ---: |
| Ofcom Annex 1 (`--rule-set ofcom`) | 12m05.83s (725.83 s) | 247.99 | 11,418.5 core-s | 15.73 | 1 |
| All six rule sets | 14m53.78s (893.78 s) | 201.39 | 18,606.8 core-s | 20.82 | 1 |

Both runs matched the reference JSON reports byte for byte (3,920,858 bytes for
Ofcom alone and 28,745,954 bytes for all six) and matched the reference HTML
reports byte for byte (302,169,814 bytes and 2,701,899,669 bytes) after
accounting for the documentation link ref ([ADR 0161](adr/0161-a-release-links-the-decision-records-at-its-tag.md)).

#### Full Dominion memory reduction (version 0.6.0)

After version 0.6.0 expanded the embedded failure stills and flash maps (bringing the all-six
*Dominion* HTML report to 5,513,901,318 bytes and JSON to 54,677,014 bytes), the unmodified
release CLI of version 0.6.0 peaked at 20.42 GiB RSS plus 6.30 GiB swap (26.67 GiB total anonymous
memory) on the 24-core, 30 GiB Intel Core Ultra 9 285 with `--threads 24`, `--json` and `--html`.
[ADR 0642](adr/0642-bound-feature-film-memory-with-disk-spilled-stills-bitsliced-maps-and-allocator-tuning.md)
reduced peak RSS by 59.5% and eliminated swap completely across three measured waves (all runs
verified byte-identical JSON SHA-256 `31812a74eb66627e590c0e85cbd24950481e59befa31d9c14f61b9ee035fd9bd`,
HTML SHA-256 `dab510b8f4f61df5f9d350ee27664cf33cd22ccea8bd758fafe07cfe47a2b248`, and exit code `1`,
measured 2026-12-24 to 2026-12-25):

| Revision | Peak RSS (`VmHWM`) | Peak Swap | Peak Total (`RSS + Swap`) | RSS vs baseline | Elapsed wall | User + Sys CPU | Major faults |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Baseline (version 0.6.0) | 20.42 GiB (`21,409,356` KiB) | 6.30 GiB | 26.67 GiB | 100.0% | 21m59.49s | 23,502.4 s | 462,509 |
| Wave 1 + Wave 2 (spilled stills, bit-sliced maps, bounded pools, shared replay pool) | 11.76 GiB (`12,330,880` KiB) | 0.00 GiB | 11.76 GiB | 57.6% (-42.4%) | 21m21.34s | 23,015.1 s | 2 |
| Wave 3 (+ glibc `mallopt` 1 MiB mmap threshold + pre-window flash release) | 8.27 GiB (`8,669,768` KiB) | 0.00 GiB | 8.27 GiB | 40.5% (-59.5%) | 21m00.64s | 22,828.1 s | 1,191 |

Per-phase peak resident set size on full 1080p *Dominion* (baseline vs Wave 3):

* Pass 1 (41 threads): 13.37 GiB (RSS + swap) -> 7.28 GiB HWM (-45.5%).
* Parallel pattern replay (77 threads): 26.67 GiB (20.42 GiB RSS + 6.30 GiB swap) -> 8.27 GiB HWM
  (-59.5% RSS, -69.0% total, zero swap).
* Post-replay stills, marks and 5.51 GB HTML streaming: 13.03 GiB (RSS + swap) -> 0.93 GiB peak
  (-92.9%), falling to 0.04 GiB while streaming the final HTML chunks.

On the 120-second 1080p stream-copy excerpt (`-ss 600 -t 120 -c copy`, `--threads 24 --memory 24GB`,
identical 1,344,849 B JSON SHA-256 `e814b7343e1d93fea550179528be071861e495c459d2a23aef3c87ff3b306faf`
and 132,015,644 B HTML SHA-256 `34f907b3dc86e36a0be11fe720f9650b47dbd6507bdec15e1fb2bf55dfaf317f`):

| Revision | Peak RSS (`VmHWM`) | Replay peak | Post-replay peak | Elapsed wall | User + Sys CPU |
| --- | ---: | ---: | ---: | ---: | ---: |
| Baseline (version 0.6.0) | 8.50 GiB (`8,908,100` KiB) | 8.50 GiB | 3.60 GiB | 41.93 s | 492.4 s |
| Wave 1 (spilled stills, bit-sliced maps, phase `malloc_trim`, bounded queues/pools) | 5.84 GiB (`6,123,832` KiB) | 5.84 GiB | 1.37 GiB | 27.89 s | 431.5 s |
| Wave 2 (+ shared replay pool, no replay `lum_q` spares, tightened `batch_cap`) | 5.49 GiB (`5,757,756` KiB) | 4.54 GiB | 1.58 GiB | 28.23 s | 438.3 s |
| Wave 3 (+ glibc `mallopt` 1 MiB mmap threshold + pre-window flash release) | 4.97 GiB (`5,216,228` KiB) | 3.43 GiB | 0.75 GiB | 29.13 s | 435.7 s |

#### Full Dominion at version 0.7.0

The code of version 0.7.0 on the whole film, measured on 2026-12-25 with 24 threads, both reports, no
`--memory`, and no other job on the machine. The musl build is the archive for Linux x86-64 that users
download, made with `cargo xtask dist` before the version number was raised. The glibc build
(`x86_64-unknown-linux-gnu`, release) was made in the CI container from the same program code
([ADR 0136](adr/0136-five-release-archives-with-musl-linux-and-a-static-windows-runtime.md)):

| Build and rule sets | Elapsed through report writing | Frames/s | CPU time | Effective cores | Peak RSS | Exit code |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| glibc, Ofcom Annex 1 (`--rule-set ofcom`) | 16m01.54s (961.54 s) | 187.2 | 13,219.5 core-s | 13.7 | 5.39 GiB | 1 |
| glibc, all six rule sets | 18m33.38s (1,113.38 s) | 161.7 | 21,290.6 core-s | 19.1 | 9.15 GiB | 1 |
| musl, Ofcom Annex 1 (`--rule-set ofcom`) | 16m24.18s (984.18 s) | 182.9 | 13,390.8 core-s | 13.6 | 4.90 GiB | 1 |
| musl, all six rule sets | 20m12.12s (1,212.12 s) | 148.5 | 22,288.5 core-s | 18.4 | 7.28 GiB | 1 |

Both builds are over the 15 minutes that
[ADR 0405](adr/0405-guard-feature-film-speed-against-a-pinned-baseline-in-ci.md) named for both rule set
choices when this was measured. For version 1.0.0,
[ADR 0693](adr/0693-a-two-hour-film-takes-less-than-16-minutes-with-all-six-rule-sets.md)
asks for less than 16 minutes with all six and less than 15 with Ofcom alone. Both builds are over that
too, and [version 1.0.0](#full-dominion-at-version-100) is within it. The archive takes 2% longer than the glibc build under Ofcom and 9% longer under all six, and needs
less memory. The JSON reports of the two builds are the same byte for byte.

With glibc, all six take 12% less time than the 21m00.64s of version 0.6.0 with the memory reduction above, and
7% less CPU time. The JSON report is the same as that of version 0.6.0 except for `tool_version`.

#### Second feature-film memory reduction (post-0.7.0)

[ADR 0685](adr/0685-bound-pass1-pattern-workers-and-replay-concurrency-for-second-memory-halving.md)
tightens Pass-1 and parallel replay bounds. An intermediate build lowered the peak of the whole 1080p
*Dominion* film from `7.28` GiB to `4.34` GiB with musl (`40%` less, all six rule sets, 24 threads, JSON
and HTML reports enabled). The target of `4.13` GiB was not reached in that run, and its elapsed time is
not known because other programs ran beside it. That build replayed on 2 workers with batches of 6
frames. The replay now has [3 workers and batches of 2](#workers-and-batches-of-the-replay), and a table
there has the film with them, measured with a trial build. With them and the later changes,
[version 1.0.0](#full-dominion-at-version-100) reaches the target with `3.94` GiB. The Pass-1 and full-film
peaks listed below were also measured under the tighter Pass-1 pattern queue (`20..=24`) and
burst-worker (`1`/`0`) limits before those limits were restored to recover `+18.9%` first-pass elapsed time and paired with early
`lum_q` return (`OracleOnly`) and `MAX_LUM_Q_SPARES = 20` (see the rejected attempt below). Parity
checks are reported per workload below:

* **Warmed alternating A/B on the stripe-heavy 120-second four-hotspot *Dominion* passage** (all six rule sets, 24
  threads, musl, JSON + HTML, base [state 4](#states-of-the-code-between-070-and-100) vs an intermediate pre-fix
  build not in this history, measured 2026-12-27; exit code `1` on all four turns, JSON and HTML reports
  byte-identical by SHA-256 between base and modified build):

| Run | Peak RSS (`VmHWM`) | Elapsed wall | User time | System time | Minor faults |
| --- | ---: | ---: | ---: | ---: | ---: |
| Base (turn 1) | 5.26 GiB (`5,515,600` KiB) | 57.78 s | 818.74 s | 59.15 s | 7.02 M |
| Modified (turn 1) | 3.46 GiB (`3,629,620` KiB) | 56.39 s | 815.64 s | 57.77 s | 6.89 M |
| Modified (turn 2) | 3.48 GiB (`3,651,060` KiB) | 55.38 s | 814.52 s | 57.00 s | 6.93 M |
| Base (turn 2, brief background backup) | 5.22 GiB (`5,468,744` KiB) | 61.39 s | 826.96 s | 60.46 s | 6.90 M |

* **Multi-stretch 580-second *Dominion* passage** (`-ss 5320 -t 580 -c copy`, all six rule sets, 24 threads, musl,
  JSON + HTML, base [state 1](#states-of-the-code-between-070-and-100) vs an intermediate build not in this history;
  exit code `1`, JSON byte-identical between base and modified build): overall peak RSS dropped 49.9% from `7.22`
  GiB (`7,566,836` KiB, peaking in replay) down to `3.62` GiB (`3,791,216` KiB, Pass 1 `3.56` GiB, replay `<= 3.62`
  GiB) with 8 steady pattern workers.
* **Full 1080p *Dominion*** (before the three follow-up Pass-1 fixes below; musl without mimalloc,
  24 threads, JSON + HTML, 2026-12-27; exit code `1`; wall time excluded because external
  browser/FFmpeg load started after minute 8; JSON SHA-256
  `ced965be2421e5233a8287c694ab0df4403f8d3203ff1ffc9649ca32eb2502d8` matches the unmodified pre-1.0.0
  build bit for bit): Replay peaked at `3.51` GiB (`p95 = 3.29` GiB, median `2.74` GiB, down from
  `6.24` to `7.26` GiB), post-replay stills/marks/HTML streaming peaked at `0.66` GiB, and Pass 1
  peaked at `4.34` GiB (`4,552,416` KiB, `0.21` GiB above the `4.13` GiB target; `4.25` GiB quiet
  spike at `t = 218` s around 21m30s to 24m30s and `4.34` GiB at `t = 1383` s around 111m40s to
  116m40s).
* **Follow-up build with three Pass-1 spike fixes (an earlier form of
  [#1169](https://github.com/martinfrancois/seizurecheck/pull/1169) on
  [state 5](#states-of-the-code-between-070-and-100) vs the build above, musl, 24 threads, JSON + HTML):** compared
  against the pre-fix build above, a later build adding chunked `eval_exact_dropped_batch` (4 concurrent scratches),
  idle-trimmed worker `CompactPlanes` after 64 calm frames, and Pass-1 `PatternDetector` bound-map release
  (alongside intervening lazy red-share, counting and batching changes; the three fixes were not isolated in this
  comparison) lowered the 21m30s to 24m30s passage from `3.38` GiB (`3,540,696` KiB) to `3.24` GiB (`3,399,508` KiB,
  `-138` MiB, `-8.7` s user, `-3.9` s sys, `-2.1` s wall) and the 111m40s to 116m40s passage from `3.70` GiB
  (`3,882,900` KiB) to `3.64` GiB (`3,815,020` KiB, `-66` MiB, `-6.2` s sys, `-317k` faults). The whole film was not
  measured with this build. The JSON reports differ only in `tool_version` (`0.7.0` to `0.7.1`) with identical exit
  code `1`; the HTML reports had the same byte size and were not compared byte by byte.
* **Paired `film_speed` peak memory (`--frames 240 --repeat 1`, Linux container, base
  [state 4](#states-of-the-code-between-070-and-100) vs an intermediate build not in this history; all four figures
  were measured before `release_flash_on_feed_end` was enabled in `film_speed`, and the 24-thread figures were also
  measured before `film_speed` was updated from 4 replay workers to 2, while the 4-thread CI gate already used 2
  workers under the old formula):** lowered peak RSS in all four cases (`-158` MiB at 4t all six, `-22` MiB at 4t
  Ofcom, `-303` MiB at 24t all six, `-356` MiB at 24t Ofcom); the ADR 0642 `film_speed` CI ceilings in
  `docs/performance-baseline.toml` remain unchanged.

The pinned baseline `6643b6bf` (glibc) ran again on the same day under Ofcom: 12m32.15s, 11,418.4 core-s,
15.2 effective cores and a peak RSS of 12.04 GiB. Against that, version 0.7.0 with glibc takes 28% longer and 16% more CPU
time. The operating system of the machine was installed anew after the runs of 2026-12-17 at the top of this
section, which costs 4% of time and no CPU time. The rest is the program.
[Issue 861](https://github.com/martinfrancois/seizurecheck/issues/861) is about winning the time back, and
[issue 1010](https://github.com/martinfrancois/seizurecheck/issues/1010) about the speed check in CI, which didn't
show the loss.

##### Workers and batches of the replay

After the full parallel pass the replay runs on 3 workers from 18 threads on, after the small one always
on 2, and each measures batches of 2 frames
([ADR 0710](adr/0710-the-replay-measures-two-frames-at-a-time.md)). Batches had 4 frames until 2026-12-28.

The size of 4 came from seven combinations on the 580-second passage above, all six rule sets, 24 program threads on
16 reserved processors, both reports, `--memory 20GB`, two rounds in opposite order. Measured
2026-12-27 with a trial build (musl, mimalloc 3.7.2) that also holds other speed changes planned for
1.0.0. Only the two numbers differ between the programs. All 14 checks ended with exit code `1` and
wrote the same two reports:

| Workers x batch | Replay, two rounds | Whole check, two rounds | Highest peak RSS |
| --- | ---: | ---: | ---: |
| 4 x 12 | 31.5 / 31.1 s | 143.5 / 142.9 s | 6,923 MiB |
| 4 x 6 | 31.7 / 31.1 s | 144.3 / 142.9 s | 6,622 MiB |
| 3 x 6 | 32.9 / 31.9 s | 151.6 / 143.9 s | 5,584 MiB |
| 3 x 5 | 33.4 / 32.6 s | 155.4 / 145.0 s | 4,984 MiB |
| **3 x 4** | 33.9 / 32.5 s | 150.3 / 145.0 s | 4,728 MiB |
| 4 x 4 | 34.7 / 32.8 s | 165.6 / 149.5 s | 5,649 MiB |
| 2 x 6 | 37.2 / 36.8 s | 150.3 / 148.9 s | 4,095 MiB |

The two numbers do not act in the first pass, whose time still differed by up to 19 s. The column of
the replay is therefore the one to compare. The peak lies in the replay, except with 2 workers,
where it lies in the first pass.

Two runs of the whole film on 2026-12-26 with 4 workers and batches of up to 12 frames, all six rule
sets and 24 threads, spent 80 s in the replay with the JSON report alone (glibc) and 88 s with both
reports (musl, mimalloc). Scaled to that, 3 x 4 costs the film about 5 s against 4 x 12, and 2 x 6
about 15 s. That is an estimate, not a comparison on the film. The runs of the film with
12 + 6 + 6 and 8 + 8 + 8 below use 3 x 4, but a later program. The table of the whole film at the end
of this section has batches of 2.

With rule sets of both photometric models, such as all six, 8-bit SDR video and pictures of up to
2,100,000 pixels, the three workers get equal pools on 24 to 30 threads
([ADR 0678](adr/0678-replay-workers-get-equal-pools-when-smaller-ones-cannot-measure-two-models-at-once.md)).
Before, a stretch that looked much longer than the others got 12 of 24 threads, and the pools of 6
measured the patterns for the two photometric models one after the other. The same passage, 24 program
threads on all 24 processors, both reports, `--memory 20GB`, six rounds in alternating order. Measured
2026-12-27 with a trial build that could force either division. All 12 checks ended with exit code `1`
and wrote the same two reports. Times are means, the peak is the highest of six:

| Division | Whole check | Replay | CPU time | Highest peak RSS |
| --- | ---: | ---: | ---: | ---: |
| 12 + 6 + 6 | 126.9 s | 33.7 s | 2,152 core-s | 5,659 MiB |
| **8 + 8 + 8** | 121.6 s | 28.0 s | 2,194 core-s | 5,091 MiB |

Before this change the first pass left 55 or 67 frames open in one stretch of this passage, and that decided the
division. Two checks with the same program could therefore differ by 5 s and several hundred MiB. Look at the division
before comparing older numbers of this passage.

On the whole film the difference is much smaller. One run of each in the night to 2026-12-28 with the
same trial build, all six rule sets and both reports on 24 threads: the replay took 84.2 s with 12 + 6 + 6 and 82.0 s with
8 + 8 + 8, and the peak was 5,248 and 5,152 MiB. Two runs with 8 + 8 + 8 and four other speed changes took
83.7 s and 85.6 s, so 2 s are little more than the spread between runs. One run of each therefore does not
prove a gain on the film.

Batches of 2, 3 and 4 frames with three workers, measured 2026-12-28 on GitHub's runners with 4 processors: two
made-up videos of 106 seconds with four open stretches, 24 program threads, all six rule sets, both reports, a trial
build (musl, mimalloc 3.7.2) that reads the size from the environment. All checks of a video gave the same reports. The
order was not alternated, and the figures say nothing about the time on 24 processors, which follows below:

| Video | Batch | Highest peak RSS of the replay | Replay |
| --- | ---: | ---: | ---: |
| Moving test picture | 4 | 2,238 / 2,235 MiB | 43.2 / 43.2 s |
| | 3 | 2,225 / 2,202 MiB | 45.0 / 46.0 s |
| | **2** | 2,002 MiB | 45.2 s |
| Still background | 4 | 1,618 / 1,640 MiB | 29.4 / 29.2 s |
| | 3 | 1,623 / 1,625 MiB | 31.6 / 32.0 s |
| | **2** | 1,251 MiB | 30.4 s |

With 4 decoded frames waiting for each worker instead of 8, the peak stayed the same (2,233 against 2,231 MiB, 1,641
against 1,635 MiB). The replay took 44.2 against 43.0 s and 34.8 against 35.4 s, one check each.

The same on the 580-second passage above, 24 threads, all six rule sets, both reports, `--memory 32GB`, one check each on
2026-12-28 with another trial build (musl, mimalloc 3.7.2) that holds more of the changes planned for 1.0.0. All
three checks ended with exit code `1` and wrote the same two reports. Other programs ran beside them, with a load of 53
to 74 at the start and end of the checks, so the elapsed times are left out. The peak RSS is the kernel's own figure. The
peaks of the two parts were read about five times a second and can be too low. In the third check 538 MiB went to the swap
file, so all its peaks may be too low:

| Batch | Peak RSS | Peak of the first pass | Peak of the replay | Processor time | Minor faults |
| --- | ---: | ---: | ---: | ---: | ---: |
| 4 | 4,755 MiB | 4,014 MiB | 4,721 MiB | 2,435 s | 27.1 M |
| **2** | 4,125 MiB | 4,065 MiB | 4,124 MiB | 2,456 s | 21.7 M |
| 2, 4 decoded frames waiting instead of 8 | 4,166 MiB | 4,011 MiB | 4,063 MiB | 2,434 s | 22.2 M |

With batches of 2 the replay of the whole film took 99.2 s, and only 11.7 threads were busy, because a worker started
nothing new until its threads had measured one batch and its detectors had taken over the other. Since
[ADR 0713](adr/0713-a-replay-worker-reads-on-while-it-measures.md) it reads on instead. Measured on 2026-12-28 with
trial builds (musl, mimalloc 3.7.2) that hold the other changes planned for 1.0.0 and take the number of batches at once
from the environment: 24 threads, all six rule sets, both reports, `--memory 32GB`, almost nothing else running, one check
each. All checks of a video ended with exit code `1` and wrote the same two reports. The peaks of the replay were read
about five times a second on the passage and once a second on the film. The 580-second passage:

| Batch | Batches at once | Replay | Threads busy | Peak of the replay | Peak RSS |
| --- | ---: | ---: | ---: | ---: | ---: |
| 2 | 2, waiting for both | 35.1 s | 11.5 | 3,583 MiB | 3,632 MiB |
| **2** | **2, reading on** | 29.8 s | 15.1 | 3,899 MiB | 3,967 MiB |
| 2 | 3 | 30.8 s | 14.6 | 3,923 MiB | 4,013 MiB |
| 2 | 4 | 30.8 s | 14.6 | 4,375 MiB | 4,463 MiB |
| 1 | 3 | 31.9 s | 13.1 | 3,706 MiB | 3,785 MiB |
| 1 | 4 | 30.6 s | 14.4 | 3,772 MiB | 3,860 MiB |

The whole film:

| Batch | Batches at once | Replay | Peak of the replay | Peak RSS | Whole check |
| --- | ---: | ---: | ---: | ---: | ---: |
| 2 | 2, waiting for both | 99.2 s | 3,851 MiB | 4,007 MiB | 965.0 s |
| **2** | **2, reading on** | 85.7 s | 3,894 MiB | 4,052 MiB | 960.4 s |

Other changes to the replay were tried and dropped: see
[Threads of their own for the detectors](#pattern-replay-and-parallel-orchestration).

##### Shared map pool in the replay

Sharing one 6-entry `MapBufferPool` across concurrent parallel replay workers without mid-batch
trimming ([ADR 0711](adr/0711-share-one-six-entry-map-buffer-pool-across-parallel-replay-workers.md))
bounds idle `15.8` MiB (`16.6` MB) full-frame maps to 6 across all workers instead of 8 per worker.
On the 580-second *Dominion* passage (all six rule sets, 24 threads on 16 reserved processors,
musl + mimalloc 3.7.2, `MIMALLOC_ARENA_PURGE_MULT=0`, equal 8+8+8 replay pools, 4-frame batches,
warmed alternating pairs on 2026-12-28 beside concurrent background load, so wall times are
omitted; all 10 checks exited `1` with byte-identical JSON and HTML reports):

| Memory limit and workers | Variant | Mean peak RSS (`VmHWM`) | Highest peak RSS | Replay sampled peak (mean / max) | CPU time (user / sys) | Minor faults (mean) |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `--memory 20GB`, 3 x 4 (3 pairs) | Per-worker 8-entry pool | 4,731.2 MiB | 4,860.3 MiB | 4,616.0 / 4,702 MiB | 2,276.8 s (2,182.7 / 94.1) | 34.93 M |
| `--memory 20GB`, 3 x 4 (3 pairs) | **Shared 6-entry pool** | **4,537.1 MiB** | **4,582.1 MiB** | **4,448.0 / 4,498 MiB** | 2,298.4 s (2,202.9 / 95.4) | 35.36 M |
| `--memory 4.1GB`, 2 x 4 (2 pairs) | Per-worker 8-entry pool | 3,440.2 MiB | 3,467.5 MiB | 3,300.5 / 3,352 MiB | 2,345.9 s (2,261.8 / 84.1) | 26.43 M |
| `--memory 4.1GB`, 2 x 4 (2 pairs) | **Shared 6-entry pool** | **3,397.3 MiB** | **3,447.6 MiB** | 3,311.5 / 3,401 MiB | 2,352.3 s (2,267.8 / 84.5) | 26.83 M |

One `20GB` candidate run (`r2`) swapped out `88.5` MiB under concurrent machine load (`0` KiB swap
on the other five `20GB` runs and on both `4.1GB` candidate runs; one `4.1GB` base run swapped out
`362.5` MiB). Conservatively adding 100% of that `88.5` MiB swap back still gives `-164.6` MiB mean
and `-278.2` MiB max at `20GB`, while minor faults rose by only `+0.43 M` (`+1.23%`) and CPU work
changed by `+21.6 +/- 19.0` core-s (`+0.96% +/- 0.84%` SE; pairs `+57.3`, `+15.0`, `-7.5` core-s).

##### Flushing pending Pass-1 flash counts before replay

Finishing pending `SynchronyGate` flash counts (`count_runs(true)`) at Pass-1 release and freeing
their gate buffers, run rings and kept twin or stand-in stages, together with `in_cells`, Pass-1
`map_pool` and decoder `plane_pool`, before parallel replay starts
([ADR 0712](adr/0712-finish-pending-pass1-flash-counts-and-release-pass1-pools-before-replay.md))
removes dead Pass-1 flash state from the replay peak. On the 580-second *Dominion* passage (all
six rule sets, 24 threads, both reports, `--memory 32GB`, combined musl + mimalloc 3.7.2 trial
build with 3 replay workers, 2-frame batches and a shared 6-entry `MapBufferPool`, one check each
beside concurrent background load on 2026-12-28 so elapsed times are omitted; both checks exited
`1` with `0` KiB swap and byte-identical JSON and HTML reports):

| Variant | Peak RSS (`VmHWM`) | Peak of Pass 1 | Peak of the replay | Processor time | Minor faults |
| --- | ---: | ---: | ---: | ---: | ---: |
| Flush deferred to `finish_with` | 4,124.8 MiB | 4,065 MiB | 4,124 MiB | 2,455.6 core-s | 21.74 M |
| **Flush at Pass-1 release** | **4,003.0 MiB** | 3,985 MiB | **3,904 MiB** | 2,318.2 core-s | 22.25 M |

#### Full Dominion before version 1.0.0

**These are not the figures of version 1.0.0**, which are in [the next section](#full-dominion-at-version-100). The program was an unreleased musl build with the open speed
changes for version 1.0.0 and the changes of [issue 1097](https://github.com/martinfrancois/seizurecheck/issues/1097)
and [issue 1009](https://github.com/martinfrancois/seizurecheck/issues/1009). The same code was built twice, once with
musl's own allocator, which version 0.7.1 has, and once with `mimalloc` 3.3.2. Version 1.0.0 has `mimalloc` 3.7.3 in
its Linux programs ([ADR 0661](adr/0661-the-musl-programs-allocate-with-mimalloc.md)), and its code changed after these
runs.

Measured once for each row on 2026-12-27 with 24 threads, both reports and no `--memory`, on a Core Ultra 9 285
limited to 65 W on average over 56 seconds. Everything else on the machine, the measuring included, took 0.6 to 0.9
cores on average beside each run. An earlier run of the `mimalloc` build with all six took 20 minutes and is left out,
because other programs used 5 to 11 cores beside it:

| Allocator and rule sets | Elapsed through report writing | Frames/s | CPU time | Effective cores | Peak RSS | Exit code |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| musl's own, Ofcom Annex 1 (`--rule-set ofcom`) | 14m30.57s (870.57 s) | 206.8 | 12,390 core-s | 14.2 | 4.83 GiB | 1 |
| musl's own, all six rule sets | 19m35.36s (1,175.36 s) | 153.1 | 21,249 core-s | 18.1 | 7.26 GiB | 1 |
| `mimalloc` 3.3.2, Ofcom Annex 1 (`--rule-set ofcom`) | 14m13.98s (853.98 s) | 210.8 | 12,085 core-s | 14.2 | 5.17 GiB | 1 |
| `mimalloc` 3.3.2, all six rule sets | 17m15.60s (1,035.60 s) | 173.8 | 20,024 core-s | 19.3 | 8.24 GiB | 1 |

The JSON and HTML reports of the two builds are the same byte for byte.

The musl archive of version 0.7.0 has musl's own allocator too, so the first two rows are the ones to compare with it.
Under Ofcom the newer code takes 12% less time and 7% less CPU time. Under all six it takes 3% less time and 5% less
CPU time. The peak RSS is about the same, 1% lower under Ofcom and less than 1% lower under all six. The runs were on
different days and there is one of each, so 3% is too little to be sure of.

On the same code, `mimalloc` 3.3.2 takes 12% less time than musl's allocator under all six and its peak RSS is 13%
higher. Under Ofcom it takes 2% less time, which one run of each can't tell from chance, and its peak RSS is 7%
higher. Version 3.7.2 was not measured on the whole film with this code. On 12 cuts of 20 to 23 s from it, under all six rule sets, a
build with 3.7.2 took 10.5% less time than the same code with musl's allocator, and its peak memory was 4.8% higher in
the median (two rounds on 2026-12-27). Both of those had older code, from shortly after version 0.7.0.

In these runs, Ofcom was within the 15 minutes of
[ADR 0693](adr/0693-a-two-hour-film-takes-less-than-16-minutes-with-all-six-rule-sets.md)
with either allocator, and all six were not within their 16. With musl's allocator Ofcom had only 29 s to spare, so one run can't show that it always stays within them.

A build of the same program code without the changes of the two issues ran once on 2026-12-26 with all six rule sets.
It had `mimalloc` 3.3.2 with the same settings, so it can be compared with the last row above. The JSON and HTML
reports are the same byte for byte. The steps, read from the processor time and the memory of the program four times a
second:

| Step, all six rule sets, both with `mimalloc` 3.3.2 | Elapsed before | After | CPU time before | After |
| --- | ---: | ---: | ---: | ---: |
| Until the analysis starts | 7.0 s | 1.3 s | 7 s | 7 s |
| First pass | 927 s | 937 s | 18,455 s | 18,433 s |
| Detailed replay | 79 s | 80 s | 1,482 s | 1,496 s |
| Missing still frames are read again | 8.1 s | 2.5 s | 69 s | 18 s |
| Pixels are counted for the marked pictures | 5.2 s | 5.2 s | 55 s | 57 s |
| Last look at the file, and the reports | 8.9 s | 9.1 s | 13 s | 12 s |
| Whole check | 1,035 s | 1,035 s | 20,081 s | 20,024 s |

The start and the second reading of still frames together got 11 s shorter. The first pass took 10 s longer. Its CPU
time is nearly the same in total, but not at the same places in the film. This is one run of each build, so it can't
show how much the two changes save in the whole check:

- After three minutes the later run was 11.6 s ahead. About half of that came from the shorter start. The other half
  came while the processor ran at a higher clock, 3.9 GHz on the performance cores in the first minute against 3.1. The
  earlier run started on a busier and warmer machine, so this half is no gain from the changes.
- Between about minutes 5 and 15 the later run fell 16 s behind that, at the same clock. About 12 s of it go with fewer
  cores at work, 19.6 against 20.0, and about 4 s with some 80 core-s more CPU time for the same part of the film. Other
  programs were first seen beside the later run in minute 5, and some ran beside the earlier run too. How much processor
  time they took in these minutes was not recorded. They may be the cause, but that is not proven, and more work from
  the changes themselves can't be ruled out.
- The fingerprint that now runs beside the first pass hashes the file twice more. That is about 15 core-s by
  calculation, and it is part of the CPU time of the first pass.

The last step did not get shorter, although the last look at the file did. That look ended about 7 s before the check,
and the rest was writing the HTML report of 6.0 GB, which takes about as long as the whole step did before.

#### Full Dominion at version 1.0.0

These are the figures for version 1.0.0. They come from the final program. It was made like the one in the archive for
Linux x86-64, with `cargo xtask dist`, shortly before the release, so it still calls itself 0.7.1. The README and
the table of ADR 0693 give its figures too. Its SHA-256 is
`fd496b42518a87efc80ccdc393673efdb39a7e2997c1587032171397ef9b4eae`. The code is
[state 11](#states-of-the-code-between-070-and-100) with later changes, among them the editions in the names of
the rule sets and `mimalloc` 3.7.3 with the settings of [ADR 0661](adr/0661-the-musl-programs-allocate-with-mimalloc.md).

Two earlier programs checked the film on the same day. The first has the SHA-256
`90ac93c6d1caa1ef07fa9b7753e81bf34282032f789a3647ab180ad39c4fb1cf`, and three changes came after it. The second,
`6fbd79f22dcfb2a3509e220348a94a1a6f5ee5e53c3e8afe16c0b6c4a7e5b8ba`, already has the two changes to the use of memory:

- The program now gives unused memory back before every analysis, and not only before one in a single pass. In a check
  of this film that is one call before the first pass.
- The [small parallel pass](adr/0651-a-parallel-pass-with-few-frames-at-once-runs-with-little-more-memory.md) starts
  at 175 bytes per pixel above the estimate instead of 145. The runs here had far more memory than that and
  took the full parallel pass, so this change doesn't touch them.
- Only the final program has the repair of [issue 1214](https://github.com/martinfrancois/seizurecheck/issues/1214),
  after which a pattern is judged the same in every run.

Each row is one run on 2026-12-29 with `--threads 24 --memory 32GB` and both reports, on a Core Ultra 9 285
limited to 65 W on average over 56 seconds. With the final program, all six started at 16:38 and Ofcom alone at
17:03, local time. With the first they started at 05:31 and 06:03, with the second at 11:33 and 12:03:

| Rule sets | Program | Elapsed through report writing | Frames/s | CPU time | Effective cores | Peak RSS | Exit code |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| all six rule sets | final | 15m44.61s (944.61 s) | 190.6 | 18,089 core-s | 19.1 | 3.94 GiB (`4,133,432` KiB) | 1 |
| all six rule sets | first | 15m48.50s (948.50 s) | 189.8 | 18,134 core-s | 19.1 | 3.90 GiB (`4,086,088` KiB) | 1 |
| all six rule sets | second | 15m30.88s (930.88 s) | 193.4 | 18,009 core-s | 19.3 | 3.84 GiB (`4,025,700` KiB) | 1 |
| Ofcom Annex 1 (`--rule-set ofcom-2017`) | final | 11m01.45s (661.45 s) | 272.1 | 11,346 core-s | 17.2 | 2.13 GiB (`2,234,740` KiB) | 1 |
| Ofcom Annex 1 (`--rule-set ofcom-2017`) | first | 11m41.34s (701.34 s) | 256.6 | 11,464 core-s | 16.3 | 2.07 GiB (`2,172,864` KiB) | 1 |
| Ofcom Annex 1 (`--rule-set ofcom-2017`) | second | 11m00.66s (660.66 s) | 272.4 | 11,314 core-s | 17.1 | 2.10 GiB (`2,200,260` KiB) | 1 |

The runs of all six lie within 17.6 s of each other and those of Ofcom alone within 40.7 s. The highest peak of all
six is 2.7% above the lowest. One run each can't show which program is faster or needs less memory, or what the
differences come from. All three programs wrote the same JSON and HTML reports byte for byte.

All runs in the table are within the limits of
[ADR 0693](adr/0693-a-two-hour-film-takes-less-than-16-minutes-with-all-six-rule-sets.md).
With the final program, all six end 15.4 s before their 16 minutes and Ofcom 3m58.55s before its 15. The peak of all
six is then 192 MiB below the 4.13 GiB (4,229 MiB) that
[ADR 0685](adr/0685-bound-pass1-pattern-workers-and-replay-concurrency-for-second-memory-halving.md)
aims for. The JSON reports have 54.7 and 6.5 MB, the HTML report of all six has 6.0 GB.

Other work took 0.42, 0.55 and 0.15 processors on average beside all six, and 0.15, 1.93 and 0.13 beside Ofcom, in
the order final, first and second program. It can only slow a check down. With one run each, another run can still take
some seconds more or less. Some starts on that day were stopped, because other work took more than three processors
for a minute. They gave no time.

**Beside more other work, all six took longer than 16 minutes.** Earlier that afternoon the final program took
16m27.94s with all six and a peak of 3.94 GiB (`4,129,644` KiB), beside 1.44 processors of other work. Ofcom took
12m01.26s with a peak of 1.97 GiB (`2,066,388` KiB), beside 1.86 processors. So both ran again, this time with at most
0.6 processors of other work as the condition, and the table has those runs. On the day before, with `mimalloc` 3.7.2
and slightly older code, all six took 15m53.19s with 0.15 processors of other work and 16m01.35s with 0.40.

| Machine during the run | All six, final | All six, first | All six, second | Ofcom, final | Ofcom, first | Ofcom, second |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Memory available at the start | 20.8 GiB | 19.7 GiB | 21.5 GiB | 21.2 GiB | 21.4 GiB | 21.4 GiB |
| Mean clock, performance and efficient cores | 3.16 and 3.12 GHz | 3.17 and 3.13 GHz | 3.17 and 3.13 GHz | 3.42 and 3.35 GHz | 3.34 and 3.30 GHz | 3.43 and 3.35 GHz |
| Temperature of the processor, mean and highest | 86 and 101 °C | 86 and 100 °C | 86 and 103 °C | 86 and 101 °C | 86 and 100 °C | 86 and 100 °C |
| Time throttled because of the temperature | 13.2 s | 16.9 s | 15.1 s | 17.2 s | 21.4 s | 12.1 s |

Against the archive of [version 0.7.0](#full-dominion-at-version-070), the final program takes 22% less time, 19% less
CPU time and 46% less memory with all six. Ofcom takes 33% less time, 15% less CPU time and 57% less
memory. The runs were on different days, and this compares one of each.

[ADR 0661](adr/0661-the-musl-programs-allocate-with-mimalloc.md) compares the film with musl's own allocator. It also
has a check of the whole film under all six rule sets with the memory that a computer with 8 GB has free, on 8 threads:
35m08s with a peak of 2.53 GiB, while up to 627 MiB lay in swap. It ran with
[the program of the ProRes checks](#one-hour-of-hd-prores), which has the first of the three later changes, in a group
of processes with a memory limit and not on a real computer with 8 GB.

#### Full Dominion with forms for AVX2

The hot loops that got a [second form for AVX2](adr/0739-hot-loops-have-a-second-form-for-avx2-chosen-while-the-program-runs.md)
after version 1.0.2 are the turning points of the luminance, the
[red shares](adr/0740-a-colour-near-the-last-red-is-told-from-the-code-values.md), the conversion, the code steps, the
luminance, and the counts of edges and of held pixels in the detailed replay. The stripe scan also keeps more lines on its
eight-lane path, without new instructions.

One run each on 2027-01-02, one after the other, with `--threads 24 --memory 32GB`, all six rule sets and both reports, on
the Core Ultra 9 285 of the runs above. Both programs were made with `cargo xtask dist`. Counts are those of user code:

| | Version 1.0.2 | With the forms for AVX2 | Change |
| --- | ---: | ---: | ---: |
| Elapsed through report writing | 16m13.10s (973.10 s) | 15m00.03s (900.03 s) | -7.5% |
| Frames/s | 185.0 | 200.0 | +8.1% |
| CPU time | 18,379 core-s | 16,850 core-s | -8.3% |
| Instructions | 138,838 G | 115,407 G | -16.9% |
| Cycles | 54,802 G | 51,232 G | -6.5% |
| Reads that missed the last cache | 398 G | 396 G | -0.5% |
| Mispredicted branches | 465 G | 379 G | -18.5% |
| Peak RSS | 3.97 GiB | 4.01 GiB | +1.0% |
| Other work beside it | 0.73 processors | 0.94 processors | |
| Exit code | 1 | 1 | |

Both programs wrote the same JSON and HTML reports byte for byte. They ran at about the same clock, 3.1 GHz on both kinds of
cores, because the processor's power limit sets it. The change doesn't touch what is held in memory, so the difference in the
peak is that between two runs.

The instructions fell by more than twice as much as the cycles, and the reads from memory hardly at all. A wider loop
saves work on pixels that are in a cache already. So a larger part of the time that is left than before goes into waiting,
for memory or for a step that has to end first.

### Reproducing the full Dominion measurements

These steps time a check of the whole film on a Linux machine and compare the reports. They serve two
purposes, which need different programs:

- **The time limits of version 1.0.0**
  ([ADR 0693](adr/0693-a-two-hour-film-takes-less-than-16-minutes-with-all-six-rule-sets.md)):
  the Linux archive that people download, on the Core Ultra 9 285 machine.
- **The pinned baseline**
  [6643b6bf](https://github.com/martinfrancois/seizurecheck/commit/6643b6bfccc817b0e73c6d04fe9c36ad2356a53b),
  or a candidate for the next one: a glibc build, as the baseline was.

A musl build and a glibc build have different allocators, so the difference between their times is not
that of the code alone.

1. **Fetch and verify the input file.** Download the publisher's 1080p MP4 from
   [dominionmovement.com/download](https://dominionmovement.com/download) (CC BY 4.0), keep the
   recorded basename `Dominion_2018_1080p.mp4` (the reports record the input filename), and verify
   its size (`4,603,402,821` bytes) and SHA-256 digest:

   ```sh
   sha256sum Dominion_2018_1080p.mp4
   # c8b26b838d869c274d66ae10c141ade54ea71622b8ed999b864ddc96b33e018c
   ```

2. **Get an uninstrumented release program.** For the time limits, take the archive for Linux x86-64
   from the release page, or build it as the release does and unpack it
   ([Releasing](releasing.md)):

   ```sh
   SOURCE_DATE_EPOCH=$(git log -1 --format=%ct) ci/run cargo xtask dist --target x86_64-unknown-linux-musl
   ```

   Write down the commit, the SHA-256 of the program, and its allocator with the settings.

   For the baseline, make a glibc build. Either build natively on the host with
   the pinned toolchain (`cargo xtask fetch-ffmpeg && cargo build --release --locked -p seizurecheck-cli`,
   yielding `target/release/seizurecheck`) or build inside `ci/run` and copy the executable out of
   the container's target volume onto the host:

   ```sh
   ci/run cargo xtask fetch-ffmpeg
   ci/run cargo build --release --locked -p seizurecheck-cli
   ci/run sh -c 'mkdir -p /work/target/perfbin && cp /var/cache/seizurecheck/target/release/seizurecheck /work/target/perfbin/'
   ```

3. **Check the program before it gets the machine.** A run takes the whole machine for about a quarter of
   an hour, so find mistakes first. The complete checks have passed on the commit. JSON, HTML and exit
   codes are the same as those of the program it is compared with, on several stream-copy excerpts from
   all over the film (step 7), with 24 threads and enough memory for the full parallel pass. At least one
   excerpt has pattern failures, so that the detailed replay runs.

4. **Check host load, RAM and cooling before starting.** No build, test or other measurement runs, and
   none starts until the run has ended. Wait until the processors are less than 12% busy for 40
   seconds. Record 1-minute load average
   (`/proc/loadavg`), available memory (`free -h`), and CPU package temperature
   (`/sys/class/thermal/thermal_zone*/temp` or `sensors`). The 24-thread all-six
   1080p25 analysis holds up to 8 decoded frames ahead and 24 before the analysis (ADR 0684). The archive
   of version 1.0.0 peaks at 3.94 GiB RSS, that of 0.7.0 at 7.28 GiB. It takes the full parallel pass only from 16.8 GB of available
   memory, so ensure at least 20 GiB of free RAM (plus 4.6 GiB if staging the MP4 on `tmpfs`) and avoid
   concurrent builds or tests. State `--memory 32GB`, as the figures of version 1.0.0 did. Then the
   program takes the full parallel pass whatever the other programs hold at the start. Warm the OS page cache once
   (`cat Dominion_2018_1080p.mp4 > /dev/null`) or stage the file on a RAM-backed filesystem so disk
   seek latency does not distort the first run.

   Record what else runs, at least every 30 seconds. The processor time of the whole machine less that
   of the program is the other work. The runs of 2026-12-29 above had between 0.13 and
   1.93 cores of it on average. Stop a run and repeat it when other work takes more than 3 cores for a minute.
   When a run ends above a time limit beside other work, repeat it with less of it, at most 0.6 cores on
   average, before it says anything about the program.

   Record the clock for the whole run as well: once a second the mean of
   `/sys/devices/system/cpu/cpu*/cpufreq/scaling_cur_freq`, separately for the 8 performance cores and the
   16 efficient cores. The Core Ultra 9 285 machine may draw 65 W on average over 56 seconds and more than
   twice that for moments. Linux shows two sets of limits in `/sys/class/powercap/`, and the lower one
   counts: on this machine 65 W in `intel-rapl-mmio:0` against 200 W in `intel-rapl:0`. The processor states
   up to 5.6 and 4.7 GHz for the two kinds of cores. In a minute with all 24 already busy with other work
   they ran at a median of 3.3 and 3.4 GHz, at 86 °C and without thermal throttling (2026-12-26). The power
   itself was not measured. Two things to expect:

   - A short run can profit from a high clock at first, and so can whichever program runs first. Load the
     machine for a minute right before the first run that counts, and use the ABBA order of
     [Performance engineering](agents/performance-engineering.md).
   - Over a long video, more cores at work share the same power, so each can run at a lower clock. Filling
     idle cores can still save much time, but less than the number of cores suggests. Compare the elapsed
     time and the instructions. Core-seconds also rise when the clock falls.

5. **Run Ofcom-only and all-six back to back with `/usr/bin/time -v` and `--threads 24`.** Write
   outputs to a clean temporary directory on a disk-backed filesystem with at least 12 GiB free (the
   all-six HTML report embeds still frames for every failure and had 5.51 GB before
   [ADR 0670](adr/0670-the-still-frames-are-compressed-at-the-fast-level.md). The pictures in it, each
   counted once, had 2.9 GB, and they wait in a temporary file in the same directory while the command
   runs. Both are larger since: at version 1.0.0 the report has 6.0 GB, the pictures by estimate 3.1 to 3.2 GB):

   ```sh
   out="$(mktemp -d)"
   bin=/path/to/seizurecheck # the program of step 2
   film=/path/to/Dominion_2018_1080p.mp4

   /usr/bin/time -v "$bin" --threads 24 --memory 32GB --rule-set ofcom-2017 \
     --json "$out/ofcom.json" --html "$out/ofcom.html" "$film"

   /usr/bin/time -v "$bin" --threads 24 --memory 32GB \
     --json "$out/all6.json" --html "$out/all6.html" "$film"
   ```

   Record elapsed wall time, `User time + System time` (total core-seconds), effective cores
   (`(user + sys) / wall`), maximum resident set size, exit code (`1` for both), and post-run load
   average and CPU temperature.

   To compare two programs, run both under the same rule sets before the other choice, and repeat in the
   order A, B, B, A when the difference is small. Runs on different days, or with other work beside one
   of them, don't show a small difference.

6. **Verify bit-exact parity against a reference build.** On the same crate version and input
   basename (`Dominion_2018_1080p.mp4`), compare JSON byte for byte (`cmp`). Across crate versions
   or release tags, normalize `tool_version` in JSON and HTML as well as the ADR 0161 documentation
   link ref (`blob/<ref>/docs/`) in HTML before comparing byte for byte. The images in the HTML differ
   on the two sides of [ADR 0670](adr/0670-the-still-frames-are-compressed-at-the-fast-level.md), so
   decode them there and compare their pixels.

7. **Rapid local iteration before full-film runs.** During optimisation work, avoid running the
   full film, about 16 minutes at version 1.0.0, after every small edit. Use
   `cargo xtask benchmark --against-baseline --suite film`
   plus standalone stream-copy excerpts (`ffmpeg -ss <start> -t <seconds> -i Dominion_2018_1080p.mp4 -c copy excerpt.mp4`)
   analysed without `--from`/`--to` (time-range flags disable frame-threaded decoding and parallel
   analysis), tracking both CPU time and wall time, then confirm meaningful wins on back-to-back
   full *Dominion* runs. See [Performance engineering](agents/performance-engineering.md).

### A reference rate for HD

[Itochu's HD test](https://itochu-cable-systems.jp/esb/category/useful/cambridge-research-systems/hfpa-desktop/2024/03/6972/)
measured about 15 minutes for HardingFPA Desktop 6.2.1 to check one hour of HD ProRes 422
under Ofcom on a Xeon E5-1620 v3. That rate would give 30 minutes for two hours. The test
doesn't give an exact frame rate or raster, and the machine here is different. The next two sections
have ProRes on this machine: an hour that repeats ten minutes six times, and a real half hour. By the
half hour, an hour of *Dominion* takes about 20 minutes with version 1.0.0 on the Core Ultra 9 285, not 15.

In [Itochu's separate UHD test](https://itochu-cable-systems.jp/esb/category/useful/cambridge-research-systems/hfpa-desktop/2024/01/6946/),
one hour of 59.94p video took 38 minutes in SDR and 78 minutes in HDR on a Xeon W-2133.
The HD rate gives little guidance for those inputs.

To measure the cost of selecting all six rule sets, run the CLI twice on the same file
with both reports enabled. Add `--rule-set ofcom-2017` only to the second command.
On 6,512 frames from *Dominion*, one experimental build took 74.430 s for all six and
42.094 s for Ofcom alone. The extra rules added 77% on these excerpts. The sample covers
the first 100 seconds, 100 seconds starting at second 1,000 and 60 seconds starting at
second 700. Scene mix and the amount of detailed pattern analysis affect the ratio.

### One hour of HD ProRes

[Issue 694](https://github.com/martinfrancois/seizurecheck/issues/694) aims at 15 minutes for one
hour of HD ProRes 422 under Ofcom. **By a real half hour, an hour of *Dominion* would miss that by about
5 minutes.** The file of this section stays under 15 minutes, but it repeats the same ten minutes six times.
The real half hour, in [the next section](#a-real-half-hour-of-hd-prores), gives about 20 minutes for an hour.

All rows were measured on the Intel Core Ultra 9 285 with 24 threads and both reports written. The first four are of
2026-12-25, with no other job on the machine and with builds for glibc, made in the CI container, not the musl build
of the release archives. The last one is of 2026-12-29, with 0.83 processors of other work on average:

| Program | Rule sets | Elapsed | Frames/s | CPU time | Effective cores | Peak RSS |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `4eb6cd07`, one decoder thread | Ofcom | 23m51.70s | 62.9 | 14,029.7 core-s | 9.8 | 2.57 GiB |
| The same with [#992](https://github.com/martinfrancois/seizurecheck/pull/992), several decoder threads | Ofcom | 15m05.02s | 99.4 | 15,942.1 core-s | 17.6 | 2.73 GiB |
| Version 0.7.0 | Ofcom | 14m52.19s | 100.9 | 15,645.0 core-s | 17.5 | 2.61 GiB |
| `4eb6cd07` with #992 | All six | 36m53.48s | 40.7 | 39,118.6 core-s | 17.7 | 6.49 GiB |
| Version 1.0.0, shortly before the release | Ofcom | 14m37.55s | 102.6 | 14,944.0 core-s | 17.0 | 1.85 GiB |

**The program of version 1.0.0** in this section and the next was made with `cargo xtask dist`, like the archive for
Linux x86-64, so it is a musl build. It still calls itself 0.7.1. Its SHA-256 is
`de22a79ee8e8ba5fdf26f27b86e3fb4437722d65d02b2705e3ca8884a23f6f9a`. Two things changed after it. The
[small parallel pass](adr/0651-a-parallel-pass-with-few-frames-at-once-runs-with-little-more-memory.md) now starts
at 175 bytes per pixel above the estimate instead of 145. None of these runs had an amount of memory near that
limit. And [issue 1214](https://github.com/martinfrancois/seizurecheck/issues/1214) was repaired. The runs here
weren't repeated with that. On two passages of *Dominion* of one minute each, the mean times of four runs with and
without the repair differed by less than 0.5%.

* **Ofcom alone:** decoding on several threads takes 37% off the time, for 14% more CPU time. Version 0.7.0
  is just under 15 minutes on this repeated file, and version 1.0.0 took 14.6 s less than that. That is one run of
  each, on different days and with different C libraries. The peak memory is 29% lower. Without repeats an hour takes
  about 20 minutes ([the next section](#a-real-half-hour-of-hd-prores)).
* **All six:** the hour took about 37 minutes, 2.4 times as long as Ofcom alone. Decoding on several
  threads hardly helps here, because the analysis sets the pace. The minute below shows it. The program of version
  1.0.0 didn't run the hour under all six.

Each program ran the hour once. How much a run varies comes from one minute of the same film, three
runs for each program in turning order, as median and range:

| Rule sets | `4eb6cd07` | With #992 | Difference of the medians |
| --- | ---: | ---: | ---: |
| Ofcom | 21.19 s (21.10 to 21.72) | 14.22 s (14.15 to 14.31) | -32.9% |
| All six | 35.61 s (35.55 to 36.18) | 33.99 s (33.84 to 35.29) | -4.5% |

The JSON and HTML reports of the two programs are the same byte for byte in all six pairs of the
minute and for the hour under Ofcom. Version 0.7.0 gives the same two reports for the hour as well. The
hour under all six rule sets ran only with #992, because the minute shows so little difference between
the programs.

The same minute on 2026-12-29, with the archive of version 0.7.0 for Linux x86-64 and the program of version 1.0.0,
again three runs each in turn. The time is median and range, the peak the highest of the three:

| Rule sets | 0.7.0 | 1.0.0 | Difference of the medians | Peak RSS, 0.7.0 and 1.0.0 |
| --- | ---: | ---: | ---: | ---: |
| Ofcom | 13.87 s (13.70 to 14.33) | 11.05 s (10.85 to 11.44) | -20.3% | 1.66 and 1.26 GiB |
| All six | 33.61 s (33.55 to 33.95) | 29.45 s (29.32 to 29.61) | -12.4% | 4.13 and 2.04 GiB |

For the hour under Ofcom and for the minute, the JSON reports of the two versions differ only in the version numbers
and in the names of the rule sets and of their interpretations.

**The files.** Both are ProRes 422 standard, 1920 by 1080, 25 frames a second, progressive, 10-bit 4:2:2
(`yuv422p10le`), BT.709, with a time base of 1/12800, converted from the 1080p copy of *Dominion* with
`ffmpeg -c:v prores_ks -profile:v standard`. The minute (seconds 1,000 to 1,060 of the film) has
1,500 frames and 875,321,157 bytes, the hour 90,000 frames. The program was given `--memory 6GB` for
Ofcom and `--memory 20GB` for all six, enough for the parallel pass in both.

**How the hour differs from a real one.** Its file holds ten minutes of the film (seconds 1,000 to 1,600) and
lists them six times, so it takes 9.24 GB instead of about 55.4 GB:

* The scenes repeat.
* The program reads the whole file for its fingerprint before the analysis, and once more at the end. The two
  took about 40 s together with the programs of 2026-12-25, 0.47 GB/s. For a real hour they take about 4 minutes, by
  the half hour in the next section. Version 1.0.0 hashes a file as small as the repeated one
  [beside the analysis](#the-fingerprint-beside-the-analysis), but not a real hour on this machine.
* From the second pass on, the pictures can come from the page cache. The disk isn't the limit either way: it
  read 2.0 GB/s past the page cache, which is 28 s for 55.4 GB.

**Per picture**, ProRes costs more CPU time than the film's own H.264, partly because video above 8 bits misses
the fast paths of the analysis
([#984](https://github.com/martinfrancois/seizurecheck/issues/984),
[#985](https://github.com/martinfrancois/seizurecheck/issues/985)).

### A real half hour of HD ProRes

The half hour is 45,000 different frames: seconds 1,000 to 2,800 of *Dominion*, converted like the files of
the section above, 27,275,217,936 bytes. Measured on 2026-12-29 on the same machine with
[the program of version 1.0.0](#one-hour-of-hd-prores), 24 threads, both reports written, `--memory 6GB` and Ofcom
alone. The half hour wasn't in the page cache at the start of either run. Version 0.7.0 didn't run on it.

| Run | Elapsed | CPU time | Peak RSS | Other work on average |
| --- | ---: | ---: | ---: | ---: |
| First | 9m58.53s | 7,444 core-s | 1.78 GiB | 0.53 processors |
| Second | 9m57.30s | 7,518 core-s | 1.78 GiB | 0.68 processors |

**By this, an hour takes about 19 minutes 56 seconds**, twice the mean of the two runs. The rule was
fixed before the runs: the whole time counts twice, because the hashing and the analysis both grow with the
length. No real hour was measured. The two runs gave the same JSON and HTML reports byte for byte. A trial program of
the day before gave 20 minutes 4 seconds in the same way, but on the repeated hour it took 14m19.75s, 17.8 s less than
version 1.0.0. These runs can't tell the two apart.

Where the time of the half hour goes, in seconds:

| Part | First run | Second run | Mean | Processors busy |
| --- | ---: | ---: | ---: | ---: |
| Hashing before the analysis | 60.3 | 59.3 | 59.8 | 0.7 |
| First pass | 399.5 | 399.1 | 399.3 | 18 |
| Still frames and first part of the replay | 21.0 | 21.4 | 21.2 | 5 |
| Rest of the replay, one long stretch with one reader | 59.4 | 59.4 | 59.4 | 2.5 |
| Hashing at the end | 58.3 | 58.2 | 58.2 | 0.7 |

The two rows of the replay come from the positions in the file and the processor time while the program
ran, not from a log of the program.

* **The replay may grow differently.** It depends on what the scenes show, so another half hour can have more
  or less of it. But even with no still frames and no replay at all, and a first pass like this one, an
  hour would take 17 minutes 15 seconds.
* **The hashing takes a fifth of the time.** This file is larger than half of the free memory, so it doesn't get
  the shorter way of [the next section](#the-fingerprint-beside-the-analysis). A real hour of 55.4 GB would need
  about 111 GB of free memory for it, the repeated hour of 9.24 GB only 18.5 GB.
  [Issue 1203](https://github.com/martinfrancois/seizurecheck/issues/1203) has two ideas for such files.
* **Version 0.7.0** took 14.6 s longer on the repeated hour. The shorter hashing of that file may account for all of
  it, and a file of 55 GB doesn't get it on this machine. The two builds also differ in their C library and allocator.
  So the repeated hour doesn't show which version would check a real hour faster.

### The fingerprint beside the analysis

Since [issue 1009](https://github.com/martinfrancois/seizurecheck/issues/1009) the program hashes the
blocks of the file on several threads before the analysis, takes the fingerprint of the whole file beside
it, and hashes the blocks again at the end
([ADR 0503](adr/0503-the-analysis-starts-beside-the-first-fingerprint.md)).

Measured on 2026-12-27 on the Core Ultra 9 285 with nothing else of weight running, the musl build of
both. "Before" is 8154e494. Each run was `seizurecheck --rule-set ofcom --json r.json --html r.html` with
the threads in the table. The film ran with `--to 10`, which checks its first ten seconds. The files were
in memory. Two runs of each in turn, and the mean of the elapsed time in seconds:

| File | Threads | Before | After | CPU time before | CPU time after |
| --- | ---: | ---: | ---: | ---: | ---: |
| *Dominion*, 4.6 GB, first 10 s | 24 | 14.6 | 8.5 | 20.5 | 35.9 |
| ProRes 422, 80 MB, 5 s | 24 | 1.51 | 1.30 | 16.4 | 16.6 |

The JSON and HTML reports and the exit codes are the same, and the peak memory rises by about 1%. The
whole film ran with this change only together with others, above all that of
[issue 1097](https://github.com/martinfrancois/seizurecheck/issues/1097)
([the steps](#full-dominion-before-version-100)).

Where the time goes for the film, from when the program opens the file, seen with `strace`, which makes
each run a little longer. In seconds, again the mean of two runs:

| Threads | Build | Before the analysis | Analysis | Last look and reports | Whole check |
| ---: | --- | ---: | ---: | ---: | ---: |
| 24 | before | 6.8 | 1.3 | 6.8 | 14.9 |
| 24 | after | 1.4 | 1.4 | 6.4 | 9.3 |
| 4 | before | 6.9 | 1.3 | 6.8 | 15.0 |
| 4 | after | 1.8 | 1.5 | 6.3 | 9.6 |

What is left at the end is mostly the fingerprint of the whole file, which one thread takes.

**More threads for the blocks** gain nothing beyond four to eight, because one thread reads for all
of them. In a test program that only hashes, which ran first and isn't the build above, the first
reading of the film took, two rounds each: 10.1 and 10.4 s as one fingerprint, 3.6 and 3.8 s in
blocks on 4 threads, 3.5 and 3.5 on 8, 3.8 and 3.7 on 12, 3.8 and 4.0 on 16, and 3.6 and 3.8 on 24.
So no more than 8 hash. These times compare the numbers of threads with each other alone.

**The first reading alone** on the runners of GitHub, for a file of 1.5 GB, in seconds. The order of before is
one fingerprint of the whole file. "From disk" means after the system had dropped its copy of the file:

| Runner | Before, in memory | Blocks, in memory | Before, from disk | Blocks, from disk |
| --- | ---: | ---: | ---: | ---: |
| Linux ARM64, 4 threads | 3.19 | 0.82 | 3.90 | 3.53 |
| macOS ARM64, 3 threads | 2.81 to 3.24 | 1.02 to 1.28 | 3.89 and 4.43 | 2.08 and 2.21 |
| Windows x86-64, 4 threads | 2.77 | 1.14 to 1.29 | not measured | not measured |

The reading beside the analysis hashes everything twice, the whole file and its blocks, on two threads. It
took up to 15% longer than one fingerprint on these runners, and as long on the film.

### Checks on the packed implementation

Three trials used 24 threads on a Core Ultra 9 285 with all six rule sets, JSON and HTML.
Each trial matched the corresponding reports byte for byte and gave the same exit codes.
The timings below compare variants within each trial.

- [Forward pattern onset tracking](https://github.com/martinfrancois/seizurecheck/pull/683)
  counted mature pixels directly on four detector calls in the 384-frame excerpt from
  [issue 681](https://github.com/martinfrancois/seizurecheck/issues/681). With tracing,
  the two runs took 8.176 and 8.107 s. The packed check took 8.031 and 8.126 s.
  The test suite uses forward tracking to cross-check the packed history.
- [Direction masks](https://github.com/martinfrancois/seizurecheck/pull/684) kept
  228,436,631 of 629,305,903 changed pixels on the short lookback path and
  147,954,333 of 448,801,301 on the shared path. These counts sum three 140-frame
  excerpts across detector calls. In separate runs without counters, the scalar
  direction test took 5.609 and 5.634 s for the three clips together. The packed
  check took 5.487 and 5.525 s.
- [WCAG strip width](https://github.com/martinfrancois/seizurecheck/pull/689)
  made little difference on those three clips. Over four runs per width the median
  total was 5.3246 s for 32 output columns and 5.3319 s for 56. The test suite
  checks the packed result against individual neighbourhood counts at strip and
  band boundaries.

### Before the performance work

These figures are for the analysis of commit `56331e0` of `main`. The example and the pictures of
this page were added later, with no change to the analysis, and measured it. 1920 by 1080, load
average 5.7 to 7.5. Figures of 2026-11-14:

| Content | Still | Flashing | Flashing red | Noise | Pan | Peak memory | Per pixel |
| --- | --- | --- | --- | --- | --- | --- | --- |
| sRGB | 25.4 ms | 123.5 ms | 241.2 ms | 358.6 ms | 78.8 ms | 669 to 722 MiB | 338 to 365 bytes |
| SDR video | 39.2 ms | 146.5 ms | 328.4 ms | 470.9 ms | 98.0 ms | 811 to 872 MiB | 410 to 441 bytes |
| PQ 10 bit | 29.0 ms | 134.8 ms | 261.8 ms | 478.5 ms | 91.9 ms | 726 to 779 MiB | 367 to 394 bytes |

The same commit at 3840 by 2160, load average 9.7 to 27. Figures of 2026-11-14:

| Content | Still | Flashing | Flashing red | Noise | Pan | Peak memory | Per pixel |
| --- | --- | --- | --- | --- | --- | --- | --- |
| sRGB | 176.5 ms | 671.4 ms | 1,171.3 ms | 1,436.2 ms | 362.4 ms | 2,668 to 2,882 MiB | 337 to 364 bytes |
| SDR video | 222.7 ms | 829.3 ms | 1,643.6 ms | 1,951.4 ms | 423.7 ms | 3,243 to 3,472 MiB | 410 to 439 bytes |
| PQ 10 bit | 124.8 ms | 590.7 ms | 1,132.4 ms | 2,061.4 ms | 933.6 ms | 2,876 to 3,097 MiB | 364 to 391 bytes |

The bytes per pixel differ by less than 1% between the two sizes, so the memory grows with the
pixels. For 4 times the pixels, the times at 3840 by 2160 are 4 to 7 times those at 1920 by 1080,
and 10 times for the pan on PQ content, which ran at a load average above 20. In the tables after
the memory work below, the same build of `main` took 2.9 to 3.5 times as long at 3840 by 2160, at a
load of 5.6 to 6.8, as at 1920 by 1080, at a load of 9 to 12. The load moves these ratios more than
the size does, so only times measured in turn in one table compare.

### After the memory work

The fastest of 3 runs of each build in turn, `main` and then the build with all three memory
changes, so that both saw the same load, 9 to 12. Figures of 2026-11-14:

| Content | Picture | Before | After | Peak memory before | Peak memory after |
| --- | --- | --- | --- | --- | --- |
| sRGB | still | 25.1 ms | 24.5 ms | 669 MiB | 116 MiB |
| sRGB | flashing | 123.2 ms | 110.7 ms | 704 MiB | 396 MiB |
| sRGB | flashing red | 251.6 ms | 226.4 ms | 710 MiB | 571 MiB |
| sRGB | noise | 371.8 ms | 386.8 ms | 722 MiB | 528 MiB |
| sRGB | pan | 84.3 ms | 78.1 ms | 716 MiB | 349 MiB |
| SDR video | still | 40.5 ms | 41.0 ms | 811 MiB | 137 MiB |
| SDR video | flashing | 150.8 ms | 139.0 ms | 849 MiB | 474 MiB |
| SDR video | flashing red | 333.8 ms | 309.9 ms | 856 MiB | 710 MiB |
| SDR video | noise | 496.0 ms | 468.1 ms | 869 MiB | 664 MiB |
| SDR video | pan | 108.5 ms | 105.4 ms | 860 MiB | 430 MiB |
| PQ 10 bit | still | 29.6 ms | 28.5 ms | 720 MiB | 113 MiB |
| PQ 10 bit | flashing | 143.2 ms | 126.7 ms | 758 MiB | 391 MiB |
| PQ 10 bit | flashing red | 286.5 ms | 241.6 ms | 762 MiB | 567 MiB |
| PQ 10 bit | noise | 494.7 ms | 446.9 ms | 776 MiB | 522 MiB |
| PQ 10 bit | pan | 99.4 ms | 87.4 ms | 770 MiB | 346 MiB |

The noise of sRGB came out slower once. A second run of the same two builds gave 376.8 ms before
and 352.7 ms after, so differences of up to 10% between two runs are the load on the machine.

At 3840 by 2160, the fastest of 2 runs of each build in turn, at a load of 5.6 to 6.8. Figures of 2026-11-14:

| Content | Picture | Before | After | Peak memory before | Peak memory after |
| --- | --- | --- | --- | --- | --- |
| sRGB | still | 83.2 ms | 102.2 ms | 2,668 MiB, 337 B/px | 390 MiB, 49 B/px |
| sRGB | flashing | 398.2 ms | 401.6 ms | 2,810 MiB, 355 B/px | 1,568 MiB, 198 B/px |
| sRGB | pan | 271.8 ms | 268.0 ms | 2,858 MiB, 361 B/px | 1,387 MiB, 175 B/px |
| PQ 10 bit | still | 102.4 ms | 101.1 ms | 2,879 MiB, 364 B/px | 372 MiB, 47 B/px |
| PQ 10 bit | flashing | 449.5 ms | 416.5 ms | 3,027 MiB, 383 B/px | 1,556 MiB, 197 B/px |
| PQ 10 bit | pan | 285.4 ms | 311.0 ms | 3,074 MiB, 389 B/px | 1,372 MiB, 173 B/px |

The memory falls to 13 to 56% of what it was. The still picture of sRGB and the pan of PQ came
out 23% and 9% slower in this table. Three more runs of each build in turn, at a load of 12 to
15, gave 120.0 ms before and 120.8 ms after for the still picture of sRGB, and 409.7 ms before
and 416.2 ms after for the pan of PQ, so the time at this size stays the same.

Flashing red and noise keep most of their memory, since every stage sees transitions on them. At
3840 by 2160 the build with the memory work peaks at 2,070 to 2,272 MiB on sRGB and PQ, 262 to
287 B/px, and at 2,637 to 2,818 MiB on SDR video, 333 to 356 B/px. Those cases still need more
than 2 GB. The parts of that memory are listed below.

After each commit in turn, measured the same way, one build after the other, at a load of 9 to
11. Figures of 2026-11-14:

| Change | sRGB still | sRGB flashing | sRGB flashing red | PQ flashing |
| --- | --- | --- | --- | --- |
| `main` | 26.5 ms, 669 MiB | 141.3 ms, 704 MiB | 306.4 ms, 710 MiB | 140.2 ms, 758 MiB |
| keep only the frames a lookback reaches | 27.1 ms, 647 MiB | 147.7 ms, 683 MiB | 300.6 ms, 689 MiB | 136.3 ms, 736 MiB |
| run rings at the first transition | 25.9 ms, 116 MiB | 144.8 ms, 456 MiB | 289.9 ms, 690 MiB | 142.8 ms, 510 MiB |
| shared counting stages | 27.0 ms, 116 MiB | 128.0 ms, 395 MiB | 236.2 ms, 572 MiB | 114.5 ms, 391 MiB |

Keeping only the frames a lookback reaches saves one plane of code values, luminance and
saturated-red flags, 22 MiB at 1920 by 1080, and changes no time. Taking the run rings at the
first transition saves the rings of every stage that never sees a transition: all of them on a
still picture and the red ones on a picture without red. Sharing counting stages saves the rings
of ISO at 30 frames per second, and on PQ content those of NHK/JBA, and the time to write them.

The largest parts of the memory then, at 30 frames per second, in bytes per pixel: 12 for the code
values of two frames, 10 per photometric model for the luminance and saturated-red flags of two
frames, 1 per detection stage for the transitions and 4 more where a rule set measures strength,
and, once a counting stage has seen a transition, 32 for its rings of seven places and each
pixel's last transition or 48 with eleven places, plus 1 for the transitions it admitted, and 8
for the strength of the newest runs where NHK/JBA measures its relaxed tier. The frames the
synchrony gate of the Trace proposal holds back and the integral images of the windows come on
top.

### On several threads

The build with bands of rows against `main` at 613346f, with the memory work and before the
pattern check, one build after the other per line, at a load of 7.8 to 18. `main` runs on one
thread; the build with bands on the number of threads its column names. Its memory is the highest
of its runs on 1, 8 and 24 threads. Figures of 2026-11-14:

| Content | Picture | `main` | 1 thread | 8 threads | 24 threads | Peak memory `main` | with bands |
| --- | --- | --- | --- | --- | --- | --- | --- |
| sRGB | still | 24.7 ms | 19.0 ms | 8.7 ms | 8.1 ms | 117 MiB, 59 B/px | 121 MiB, 61 B/px |
| sRGB | flashing | 110.3 ms | 101.4 ms | 57.0 ms | 56.0 ms | 394 MiB, 199 B/px | 399 MiB, 202 B/px |
| sRGB | flashing red | 229.4 ms | 217.1 ms | 109.5 ms | 134.3 ms | 571 MiB, 289 B/px | 576 MiB, 291 B/px |
| sRGB | noise | 376.5 ms | 363.3 ms | 285.0 ms | 283.0 ms | 528 MiB, 267 B/px | 534 MiB, 270 B/px |
| sRGB | pan | 112.6 ms | 97.9 ms | 72.3 ms | 72.4 ms | 350 MiB, 177 B/px | 360 MiB, 182 B/px |
| SDR video | still | 52.1 ms | 43.5 ms | 21.3 ms | 17.0 ms | 137 MiB, 69 B/px | 136 MiB, 69 B/px |
| SDR video | flashing | 164.2 ms | 139.2 ms | 69.4 ms | 74.7 ms | 474 MiB, 240 B/px | 480 MiB, 243 B/px |
| SDR video | flashing red | 318.0 ms | 333.7 ms | 135.1 ms | 137.2 ms | 710 MiB, 359 B/px | 716 MiB, 362 B/px |
| SDR video | noise | 571.1 ms | 540.0 ms | 304.4 ms | 299.7 ms | 664 MiB, 336 B/px | 671 MiB, 339 B/px |
| SDR video | pan | 101.5 ms | 92.0 ms | 65.3 ms | 65.2 ms | 429 MiB, 217 B/px | 429 MiB, 217 B/px |
| PQ 10 bit | still | 31.3 ms | 25.1 ms | 10.2 ms | 9.4 ms | 113 MiB, 57 B/px | 115 MiB, 58 B/px |
| PQ 10 bit | flashing | 117.4 ms | 105.2 ms | 63.1 ms | 60.8 ms | 392 MiB, 198 B/px | 398 MiB, 201 B/px |
| PQ 10 bit | flashing red | 245.7 ms | 258.2 ms | 111.1 ms | 92.9 ms | 568 MiB, 287 B/px | 569 MiB, 288 B/px |
| PQ 10 bit | noise | 436.6 ms | 417.7 ms | 306.8 ms | 297.0 ms | 522 MiB, 264 B/px | 528 MiB, 267 B/px |
| PQ 10 bit | pan | 88.3 ms | 79.9 ms | 60.7 ms | 52.8 ms | 346 MiB, 175 B/px | 352 MiB, 178 B/px |

At 3840 by 2160, the fastest of 2 runs of 30 frames, at a load of 5.7 to 12.9, with the memory
of the build with bands the higher of its runs on 1 and 24 threads. Figures of 2026-11-14:

| Content | Picture | `main` | 1 thread | 24 threads | Peak memory `main` | with bands |
| --- | --- | --- | --- | --- | --- | --- |
| sRGB | still | 98.5 ms | 76.8 ms | 33.9 ms | 390 MiB, 49 B/px | 390 MiB, 49 B/px |
| sRGB | flashing | 422.4 ms | 414.8 ms | 215.6 ms | 1,568 MiB, 198 B/px | 1,569 MiB, 198 B/px |
| sRGB | flashing red | 888.2 ms | 738.2 ms | 279.6 ms | 2,273 MiB, 287 B/px | 2,272 MiB, 287 B/px |
| sRGB | noise | 1,159.6 ms | 1,195.2 ms | 729.4 ms | 2,091 MiB, 264 B/px | 2,091 MiB, 264 B/px |
| sRGB | pan | 301.1 ms | 272.7 ms | 181.6 ms | 1,387 MiB, 175 B/px | 1,387 MiB, 175 B/px |
| PQ 10 bit | still | 103.1 ms | 75.2 ms | 31.1 ms | 439 MiB, 55 B/px | 413 MiB, 52 B/px |
| PQ 10 bit | flashing | 361.8 ms | 320.7 ms | 159.3 ms | 1,556 MiB, 197 B/px | 1,567 MiB, 198 B/px |
| PQ 10 bit | flashing red | 743.3 ms | 667.4 ms | 297.9 ms | 2,263 MiB, 286 B/px | 2,271 MiB, 287 B/px |
| PQ 10 bit | noise | 1,598.2 ms | 1,521.5 ms | 835.6 ms | 2,082 MiB, 263 B/px | 2,082 MiB, 263 B/px |
| PQ 10 bit | pan | 262.9 ms | 228.9 ms | 160.7 ms | 1,372 MiB, 173 B/px | 1,378 MiB, 174 B/px |

On one thread the build with bands takes 73 to 84% of the time of `main` on still pictures and
83 to 105% on the others. I did not trace where the gain on still pictures comes from. On 8
threads a frame takes 40 to 60% of its time on one thread where most of the work is on each pixel
alone: still pictures and flashes. Noise and the pan keep 56 to 78%. On 24 threads a frame takes
80 to 123% of its time on 8, so more than 8 threads gain little or nothing, and on this machine,
busy with other work, they can lose time. What still runs on
the whole frame decides the time there: the admission rules and the windows of WCAG and the Trace
proposal, the scene changes and the run strengths of NHK/JBA's relaxed tier. In a profile of sRGB
noise on one thread they hold 45% of the samples. The memory stays the same.

The targets are SDR video at 1920 by 1080 under all rule sets at 60 frames per second or more on 8
cores, and 3840 by 2160 within 2 GB. Neither is met. On 8 threads SDR video reaches 47 frames per
second on a still picture, 14 on flashes and 3.3 on noise. On a still picture of SDR video,
conversion, photometry and detection hold 64% of the samples in a profile on one thread; they run
on bands, but on 8 threads the frame still takes 49% of its time on one thread, and these
measurements don't break that remainder down. Where pixels change, the time goes to the steps on
the whole frame above, and on red flashes to chromaticity
([#70](https://github.com/martinfrancois/seizurecheck/issues/70)). The memory is that of the memory
work above, so red flashes and noise at 3840 by 2160 still need 2,082 to 2,272 MiB on sRGB and
PQ, and more on SDR video.

With the pattern check, which this build still runs on one thread, `main` at b139f7f takes 108.8 ms
for the still picture of sRGB at 1920 by 1080 and 182.8 ms for its flashes, and the build with bands
89.8 and 148.7 ms on 8 threads, at a load of 4.3 to 5.6. The pattern check takes most of that time,
so the next step puts it on bands too. Where the pattern check decides the time, more threads do not
help this build. In the same measurement, at a load of 4.3 to 16.6, 24 threads took 92 to 127% of
the time of 8 on the 14 pictures it measured on both, and at a load of 8.3 to 11.8 the pan of SDR
video took 305.6 ms on one thread, 356.8 ms on 8 and 408.5 ms on 24, against 347.0 ms on `main`.
Measured again with 30 frames instead of 60, the fastest of 3, two rounds of each thread count in
turn at a load of 10 to 14, the pan took 329.5 to 390.2 ms on one thread, 336.4 to 386.1 ms on 2,
399.2 to 410.1 ms on 4 and 326.2 to 386.4 ms on 8, against 377.2 to 432.6 ms on `main`. The two
rounds differ by up to 18% on one thread count. 4 threads came out slowest of the thread counts in
both rounds, by 2 to 22% against the next; 1, 2 and 8 threads changed places. So more threads give
the pan neither a gain nor a steady loss here.

The `seizurecheck` command on three clips of the real footage, before the pattern check, the fastest
of 3 runs of each build in turn, at a load of 15 to 27. `main` decodes and analyses one after the
other; the build with bands decodes on a thread of its own and analyses on 24. The memory is the
highest of the 3 runs. Figures of 2026-11-14:

| Clip | Frames | `main` | with bands | Peak memory `main` | with bands |
| --- | --- | --- | --- | --- | --- |
| Big Buck Bunny, fast cuts, 1920 by 1080, H.264, 30 fps | 242 | 28.4 s, 8.5 fps | 17.4 s, 13.9 fps | 604 MiB | 624 MiB |
| Big Buck Bunny, forest, 3840 by 2160, H.264, 60 fps | 386 | 192.7 s, 2.0 fps | 97.0 s, 4.0 fps | 2,857 MiB | 2,935 MiB |
| Cosmos Laundromat, 4096 by 2160, AV1, 10 bit, 24 fps | 204 | 103.8 s, 2.0 fps | 49.2 s, 4.1 fps | 2,670 MiB | 2,767 MiB |

The times include starting the program, opening the file and writing the report. Every verdict is
the same. The command with bands holds 20 to 97 MiB more. Up to three decoded frames account for
most of it, two waiting for the analysis and one in the decoder: 71 MiB at 3840 by 2160 and 76 MiB
at 4096 by 2160, at 16 bits per sample. I did not trace the other 7 to 21 MiB at those sizes.

With the pattern check, the fast cuts clip takes 60.9 s with `main` at b139f7f, 49.1 s with the
build with bands and `--threads 1`, which analyses on one thread and decodes on another, and
53.4 s on 24 threads, the fastest of 3 at a load of 10 to 14. The 49.1 s holds both the decoding
thread and the gain of the build with bands on one thread, so it does not show the decoding thread
alone. The pattern check on one thread decides that time, so more threads add nothing yet.

### The pattern check on bands

The pattern check on the bands of rows of
[ADR 0126](adr/0126-the-pattern-scan-hands-out-16-lines-of-a-direction-at-a-time.md), against
`main` at b139f7f, which runs it on one thread, and the build with bands of the section above,
which runs the stages before it on bands and the pattern check on one thread. All six rule sets
at 1920 by 1080, one build after the other per line, at a load of 7.1 to 21.8. Each figure is the fastest of 3 runs of 60 frames,
and the memory of each build with bands the highest of its runs on 1, 8 and 24 threads. Figures of 2026-11-14:

| Content | Picture | `main` | Stages on bands, 1 thread | 8 threads | Pattern check on bands, 1 thread | 8 threads | 24 threads | Peak memory, stages on bands | Pattern check on bands |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| sRGB | still | 127.3 ms | 145.1 ms | 136.7 ms | 152.8 ms | 46.0 ms | 52.3 ms | 281 MiB, 142 B/px | 306 MiB, 155 B/px |
| sRGB | flashing | 242.2 ms | 231.6 ms | 179.0 ms | 223.3 ms | 93.1 ms | 96.6 ms | 588 MiB, 297 B/px | 602 MiB, 304 B/px |
| sRGB | flashing red | 373.5 ms | 360.6 ms | 288.4 ms | 369.8 ms | 232.8 ms | 154.9 ms | 764 MiB, 386 B/px | 777 MiB, 393 B/px |
| sRGB | noise | 929.8 ms | 861.5 ms | 708.3 ms | 772.1 ms | 335.5 ms | 258.1 ms | 719 MiB, 364 B/px | 735 MiB, 372 B/px |
| sRGB | pan | 281.0 ms | 282.5 ms | 261.7 ms | 281.8 ms | 126.2 ms | 120.0 ms | 544 MiB, 275 B/px | 558 MiB, 282 B/px |
| SDR video | still | 178.5 ms | 156.8 ms | 143.7 ms | 154.8 ms | 47.1 ms | 43.0 ms | 390 MiB, 197 B/px | 401 MiB, 203 B/px |
| SDR video | flashing | 282.9 ms | 244.8 ms | 178.2 ms | 224.2 ms | 85.7 ms | 91.0 ms | 758 MiB, 383 B/px | 772 MiB, 390 B/px |
| SDR video | flashing red | 361.8 ms | 350.5 ms | 249.2 ms | 409.0 ms | 151.7 ms | 128.2 ms | 994 MiB, 503 B/px | 1,007 MiB, 509 B/px |
| SDR video | noise | 950.9 ms | 1,051.1 ms | 937.9 ms | 1,052.8 ms | 377.7 ms | 427.5 ms | 948 MiB, 479 B/px | 963 MiB, 487 B/px |
| SDR video | pan | 448.1 ms | 454.6 ms | 504.4 ms | 457.0 ms | 173.6 ms | 142.0 ms | 712 MiB, 360 B/px | 727 MiB, 368 B/px |
| PQ 10 bit | still | 128.1 ms | 116.3 ms | 127.7 ms | 158.0 ms | 42.0 ms | 30.3 ms | 299 MiB, 151 B/px | 291 MiB, 147 B/px |
| PQ 10 bit | flashing | 225.9 ms | 213.0 ms | 162.8 ms | 206.7 ms | 84.0 ms | 78.0 ms | 580 MiB, 293 B/px | 594 MiB, 301 B/px |
| PQ 10 bit | flashing red | 341.9 ms | 330.2 ms | 213.3 ms | 316.8 ms | 128.2 ms | 123.4 ms | 756 MiB, 382 B/px | 770 MiB, 390 B/px |
| PQ 10 bit | noise | 874.4 ms | 833.0 ms | 770.4 ms | 804.7 ms | 354.8 ms | 300.4 ms | 711 MiB, 359 B/px | 725 MiB, 367 B/px |
| PQ 10 bit | pan | 336.2 ms | 292.5 ms | 246.6 ms | 291.8 ms | 117.1 ms | 110.7 ms | 534 MiB, 270 B/px | 549 MiB, 278 B/px |

On 8 threads a frame takes 26 to 62% of its time on `main`, and 33 to 81% of its time with the
stages on bands alone; red flashes keep the most, where chromaticity decides the time
([#70](https://github.com/martinfrancois/seizurecheck/issues/70)). On one thread the pattern check on
bands takes 90 to 136% of the time of the stages on bands alone. The 136% is the still picture of
PQ: measured again, three rounds of both builds in turn at a load of 16 to 24,
the pattern check on bands took 156.8 to 168.0 ms and the stages on bands alone 156.1 to 175.8 ms.
The memory grows by 11 to 25 MiB on the pictures that hold patterns' samples, most of it the
staging plane of 12 MB; on the still picture of PQ it is 8 MiB lower, which I did not trace.

The `pattern_speed` example measures the time and the memory of the pattern check of one detector
of ITU-R BT.1702-3, on one thread, on the frames of the
[pattern model's cost table](architecture/pattern-model.md#cost). `main` at b139f7f against the
pattern check on bands, the fastest of 3 runs of 60 frames of each build in turn, at a load of 11
to 17. Figures of 2026-11-14:

| Frame | `main` | Pattern check on bands | Memory `main` | Pattern check on bands |
| --- | --- | --- | --- | --- |
| Uniform grey | 52.4 ms | 50.1 ms | 87 MiB | 100 MiB |
| Stripes, period 20 pixels | 113.8 ms | 102.5 ms | 87 MiB | 105 MiB |
| Stripes at 30 degrees, period 5 pixels | 131.2 ms | 123.0 ms | 87 MiB | 105 MiB |
| Checkerboard, squares of 8 pixels | 105.1 ms | 103.9 ms | 72 MiB | 98 MiB |
| Text-like blocks | 99.2 ms | 101.0 ms | 87 MiB | 105 MiB |
| Binary noise per pixel | 193.3 ms | 193.4 ms | 72 MiB | 97 MiB |

On one thread the pattern check on bands takes 90 to 102% of its time on `main`. It holds 13 to
26 MiB more per detector: 12 MiB of it is the staging plane, and I did not trace the rest.

At 3840 by 2160, sRGB and PQ, the same builds, the fastest of 2 runs of 30 frames, at a load of 8.4
to 29.2. The memory of each build with bands is the higher of its runs on 1 and 24 threads. Figures of 2026-11-14:

| Content | Picture | `main` | Stages on bands, 1 thread | 24 threads | Pattern check on bands, 1 thread | 24 threads | Peak memory, stages on bands | Pattern check on bands |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| sRGB | still | 545.3 ms | 598.7 ms | 452.3 ms | 531.8 ms | 127.7 ms | 989 MiB, 125 B/px | 1,039 MiB, 131 B/px |
| sRGB | flashing | 859.3 ms | 870.2 ms | 728.5 ms | 897.8 ms | 393.8 ms | 2,177 MiB, 275 B/px | 2,220 MiB, 281 B/px |
| sRGB | flashing red | 1,360.4 ms | 1,334.2 ms | 953.5 ms | 1,333.6 ms | 493.0 ms | 2,881 MiB, 364 B/px | 2,925 MiB, 370 B/px |
| sRGB | noise | 2,891.6 ms | 2,784.2 ms | 2,848.0 ms | 2,918.9 ms | 1,192.5 ms | 2,700 MiB, 341 B/px | 2,749 MiB, 348 B/px |
| sRGB | pan | 1,440.3 ms | 1,455.2 ms | 1,534.6 ms | 1,524.0 ms | 694.0 ms | 2,112 MiB, 267 B/px | 2,163 MiB, 273 B/px |
| PQ 10 bit | still | 770.2 ms | 696.2 ms | 721.9 ms | 720.8 ms | 280.3 ms | 966 MiB, 122 B/px | 1,023 MiB, 129 B/px |
| PQ 10 bit | flashing | 1,223.9 ms | 1,306.6 ms | 1,166.8 ms | 1,198.8 ms | 577.2 ms | 2,207 MiB, 279 B/px | 2,270 MiB, 287 B/px |
| PQ 10 bit | flashing red | 1,637.7 ms | 1,463.4 ms | 1,139.4 ms | 1,510.3 ms | 658.9 ms | 2,895 MiB, 366 B/px | 2,964 MiB, 375 B/px |
| PQ 10 bit | noise | 4,020.6 ms | 4,026.1 ms | 2,548.5 ms | 3,560.0 ms | 1,122.5 ms | 2,706 MiB, 342 B/px | 2,758 MiB, 349 B/px |
| PQ 10 bit | pan | 1,193.1 ms | 1,063.1 ms | 994.4 ms | 1,023.7 ms | 394.3 ms | 2,094 MiB, 265 B/px | 2,151 MiB, 272 B/px |

On 24 threads a frame takes 23 to 48% of its time on `main` and 28 to 58% of its time with the
stages on bands alone. On one thread it takes 88 to 105% of the time of the stages on bands alone.
The memory grows by 43 to 70 MiB, most of it the staging plane of 50 MB, and only the still
pictures stay within 2 GB, as on `main`.

The `seizurecheck` command on the fast cuts clip of Big Buck Bunny, 242 frames of 1920 by 1080 at 30
frames per second, the fastest of 3 runs of each build in turn at a load of 10 to 14: `main` at
b139f7f takes 57.7 s, 4.2 frames per second, and the pattern check on bands on 24 threads 17.5 s,
13.8 frames per second. That build had the same scan and frame map on an earlier `main`, before
the time range of #71. Every verdict is the same. It holds 827 MiB against 793 MiB on `main`.

The Trace sample test, `cargo test -p seizurecheck-cli --test trace`, takes 78 s with the pattern
check on bands, against 133 s with the stages on bands alone and 193 s on `main` at b139f7f, one
run each in the CI container.

The flash and pattern test binaries analyse two videos of 1920 by 1080 at once under their memory
limits. With an analysis on its memory's share of the processors
([ADR 0129](adr/0129-a-test-analysis-takes-its-memory-s-share-of-the-processors.md)) instead of
one thread, the flash binary took 254 s instead of 530 s and the pattern binary 191 s instead of
428 s, one run of each in turn in the CI container, both with the pattern check on bands, at a
one-minute load average of 1.2 to 7.5, sampled each minute.

The targets are SDR video at 1920 by 1080 under all rule sets at 60 frames per second or more on 8
cores, and 3840 by 2160 within 2 GB. Neither is met. At 3840 by 2160 the analysis of moving
pictures holds 2,151 to 2,964 MiB, the memory of the stages before the pattern check and 43 to 70
MiB more. At 1920 by 1080, on 8 threads SDR video reaches 21 frames
per second on a still picture, 12 on flashes and 2.6 on noise. In a profile of the still picture
of SDR video on 8 threads, the steps of the pattern detector that run after the map on one thread
(following the motion of a pattern, finding its area, and the detector's own loop over the
pixels) hold 9% of the samples of all threads. Spread over 8 threads, that is about half the time
of a frame. A routine of the C library that copies or fills memory holds another 12%; the profile
does not say who calls it.

### The lenient readings

[ADR 0165](adr/0165-a-failure-says-which-interpretations-it-rests-on.md) has the analysis work out
which lenient readings remove each failure. Its cost, against `main` at cd6c5bd, all six rule sets
at 1920 by 1080 on one thread.

The time per frame was no use for this comparison. Other work moved the load average of the
machine between 3 and 80 while it ran, and `cargo xtask benchmark` gave the same build 10% apart
from one run to the next. The figures below are instructions instead, which the load does not
change: `perf stat -e cpu_atom/instructions/u` in the `seizurecheck-perf-profile` container, the
process pinned to the efficiency cores with `taskset -c 8-23` so that one kind of core counts all
of it, once with 40 frames and once with 10, and the difference divided by 30. That leaves out
setting up and drawing the frames. Figures of 2026-11-15:

| Content | Picture | `main`, instructions per frame | With the lenient readings | Change |
| --- | --- | --- | --- | --- |
| sRGB | still | 1,770.8 million | 1,770.8 million | 0.0% |
| SDR video | pan | 6,402.5 million | 6,424.3 million | +0.3% |
| sRGB | noise | 8,100.5 million | 8,300.7 million | +2.5% |
| sRGB | flashing | 4,369.6 million | 4,649.5 million | +6.4% |
| PQ 10 bit | flashing red | 7,460.3 million | 7,997.4 million | +7.2% |

The flashing pictures change every pixel at every frame, the worst case for this work. An
instruction profile of the sRGB flashing picture, taken when Ofcom kept one close pair per pixel
and the cost was 5.6%, put 3.9 points in the counting stage that Ofcom reads: at each transition it
looks up the pixel's previous run in the same direction and keeps the pair when it is closer than
9 frames ([`nine-frames-are-360-ms`](adr/0165-a-failure-says-which-interpretations-it-rests-on.md)).
Most of the rest is the count of the pixels over the limit under each reading. Keeping a pair per
direction, so that a pixel whose rises or whose falls are 9 frames apart passes, added 0.8 points
on the flashing picture and 0.6 on the red one.

Three changes are in and measured. A frame at which no reading can change a count skips the counts
under the readings, and so does the relaxed tier's pass: with one pair per pixel, they took the
sRGB flashing picture from +7.2% to +5.6% and the PQ red one from +7.5% to +6.6%. With a pair per
direction, testing the older of the two pairs once instead of each in turn took them from +7.2% to
+6.4% and from +8.1% to +7.2%. A separate loop for the rings that keep no leading
edges changed nothing and was dropped.

Memory: each counting stage Ofcom reads, for luminance and for red flashes, holds 8 bytes more per
pixel once it has seen a transition, and the relaxed tier of NHK/JBA 1 byte. `analysis_speed` with
ITU-R and Ofcom on sRGB, against ITU-R alone, adds 0.4 MB on the flashing picture and 3.9 MB on
noise on `main` at cd6c5bd, and 19.5 MB and 33.1 MB with the lenient readings: 19.1 MB and 29.2 MB
more, where one and both stages see transitions. With all six rule sets the peak grew by 17 to
42 MB, 2 to 5%: sRGB flashing from 623 to 643 MB, flashing red from 829 to 871 MB, noise from 780
to 822 MB.

### Sums over the whole frame on bands

[ADR 0181](adr/0181-sums-over-the-whole-frame-are-counted-on-the-bands-and-carried-down.md) moves
the integral images of the WCAG fine pattern test, the Trace synchrony gate and the windows of the
area limit onto the bands, and then the fine pattern test's tests per pixel. Measured with the
`seizurecheck` command on the fast cuts clip of Big Buck Bunny (242 frames of 1920 by 1080, all six
rule sets, `--threads 24`): `main` at af3665b, then the first change alone, then both, each in turn
per round, 3 rounds.

Other work kept the load average at 33 to 42, more than the 24 processors, so the wall time says
little. The time on the analysis thread does: it is the CPU time of the thread that hands the bands
out and runs every step that is not on bands, read from `/proc` while the command runs. Figures of 2026-11-15:

| Build | Analysis thread, fastest | Analysis thread, 3 rounds | User CPU time of all threads | Peak memory |
| --- | --- | --- | --- | --- |
| `main` | 17.4 s | 17.4 to 20.4 s | 132.5 to 144.6 s | 1,100 to 1,103 MiB |
| integral images on bands | 12.0 s | 12.0 to 14.5 s | 140.9 to 156.9 s | 1,100 to 1,101 MiB |
| and the fine pattern test's pixels | 10.7 s | 10.7 to 12.6 s | 139.2 to 152.5 s | 1,099 to 1,101 MiB |

The analysis thread does 31% less with the first change and 38% less with both. The CPU time of
all threads, user and system, grows by 9.6 to 11.1% on 24 threads, taking the fastest run of each
build on each clip below, and by 4.6% on 8 threads: each integral image is written twice, and the
threads take part in two more hand-outs per image. On 24 threads the first change alone adds 8.9%
on the fast cuts clip.

Wall time on the fast cuts clip, the builds in turn. On 24 threads each round waited until the
load was under 12, so the load at the start of a round is 11 to 12 and rose with the runs. The
rounds on 8 and 16 threads ran at a load of 12 to 19. The load at the start of each run is in
brackets. Figures of 2026-11-15:

| Threads | Round | `main` | integral images on bands | and the fine pattern test's pixels |
| --- | --- | --- | --- | --- |
| 24 | 1 | 26.7 s (11) | 30.4 s (13) | 27.9 s (26) |
| 24 | 2 | 25.3 s (12) | 22.6 s (12) | 22.0 s (12) |
| 24 | 3 | 22.0 s (11) | 16.2 s (15) | 15.3 s (15) |
| 16 | 1 | 36.0 s (19) | | 18.2 s (19) |
| 16 | 2 | 22.2 s (14) | | 17.3 s (13) |
| 16 | 3 | 26.7 s (13) | | 18.9 s (13) |
| 8 | 1 | 31.0 s (19) | | 30.5 s (18) |
| 8 | 2 | 27.0 s (18) | | 22.5 s (15) |
| 8 | 3 | 25.6 s (13) | | 24.9 s (13) |

The fastest run with both changes took 30% less time than the fastest on `main` on 24 threads,
22% less on 16 and 12% less on 8. Both changes were faster in 8 of the 9 rounds.

At a higher load the gain on 24 threads disappears, while on 8 threads both changes stayed
faster in all three rounds. The fastest of 5 rounds on 24 threads, of 3 on 8, and of 3 or 1 on
other clips, at a load of 18 to 36. Figures of 2026-11-15:

| Clip | Threads | `main` | integral images on bands | and the fine pattern test's pixels |
| --- | --- | --- | --- | --- |
| fast cuts, 1920 by 1080 | 24 | 28.8 s, load 18 | 27.7 s, load 20 | 27.6 s, load 20 |
| fast cuts, 1920 by 1080 | 8 | 36.2 s, load 28 | 35.6 s, load 27 | 30.8 s, load 36 |
| meadow, 1920 by 1080, 60 fps, 3 rounds | 24 | 82.4 s, load 24 | | 71.9 s, load 31 |
| forest, 3840 by 2160, 60 fps, 1 round | 24 | 221.2 s, load 31 | | 284.3 s, load 34 |

There the five rounds of each build on the fast cuts clip overlap, from 27.6 to 45.4 s, and the
single runs of the forest clip differ in the other direction. A step on bands waits for its
slowest band, and with every processor of the machine in use one of 24 threads is often waiting
for a processor. I did not trace this further.

Peak memory stays within 1%: 1,258 to 1,260 MiB on the meadow clip, and 4,851 MiB on `main` and
4,861 MiB with both changes on the forest clip. `cargo xtask benchmark` on 1 and 4 threads, at a
load of 31 before and 16 after, gave 90 to 103% of `main`. Every report is the same as on `main`.

### Grouping the synchrony gate's windows

The synchrony gate of the Trace Center 2024 proposal marks windows that reach the area
limit ([ADR 0046](adr/0046-trace-2024-admits-transitions-through-a-synchrony-gate.md)).
For up to 32 consecutive positions in one row, the union bounds the count from above and
the intersection bounds it from below. If the union falls short, the gate marks none.
If the intersection reaches the limit, it marks all. Otherwise it tests each position.

A trial on `9c2b7f61` timed both paths in one release build on 2026-12-12 with Rust 1.99.1
on a Core Ultra 9 285 running Linux. The `analysis_speed` example ran the proposal alone on
alternating black and white frames at 1920 by 1080 and 30 frames per second. Each path ran
three times per thread count. The first frame has no transition, so 180 frames gave 177
calls to `Cover::mark`. The first three times in each row sum the work over all three runs.
The last column gives the fastest run, excluding the time to draw the frames.

| Threads | Positions | First integral image | Marking | Copying | Analysis per frame |
| --- | --- | ---: | ---: | ---: | ---: |
| 1 | every position | 0.206 s | 0.385 s | 0.600 s | 18.4 ms |
| 1 | groups of 32 | 0.210 s | 0.114 s | 0.608 s | 17.3 ms |
| 8 | every position | 0.118 s | 0.143 s | 0.152 s | 7.1 ms |
| 8 | groups of 32 | 0.125 s | 0.074 s | 0.166 s | 7.1 ms |

To repeat the whole analysis on a build, use the example from [How to measure](#how-to-measure).

```sh
for threads in 1 8; do
  target/release/examples/analysis_speed "Trace 2024" --content sRGB --picture flashing \
    --frames 60 --repeat 3 --threads "$threads"
done
```

Separate release builds with the changes from
[issue #584](https://github.com/martinfrancois/seizurecheck/issues/584) and the core and
command built for `x86-64-v3` confirmed the saving on one thread. The fastest run fell
from 15.3 to 14.0 ms per frame. With all six rule sets and 24 threads, the three 140-frame
*Dominion* excerpts from [issue #682](https://github.com/martinfrancois/seizurecheck/issues/682)
showed no clear saving. Over six paired runs the median elapsed time for all three was 5.177 s
without grouping and 5.190 s with it. Peak memory was 2,892 and 2,877 MiB respectively.

Both versions admitted the same pixels and directions as a direct count of each window on
384 generated frames at each of 1, 2, 3 and 16 threads. These included exact ties, clipped
windows, partial bands and several frames in step. The JSON and HTML reports matched byte
for byte and the exit codes agreed on all three excerpts.

### The pattern scan reads its lines in order

The pattern scan writes the chains of the columns and both diagonals line by line into a staging
plane ([ADR 0126](adr/0126-the-pattern-scan-hands-out-16-lines-of-a-direction-at-a-time.md)). Each
band of rows then copies them to its pixels. That copy went pixel by pixel, so each pixel of a row
read a different line. The profile is of the `seizurecheck` command on one thread on the fast cuts
clip of Big Buck Bunny: 242 frames of 1920 by 1080, all six rule sets, `main` at 8f2ff49. There
the copy held 21.5% of the samples. Gathering each line's luminance, which worked out every
sample's pixel with a `match` on the direction, held another 16.8%. The copy now goes line by line,
reading each line's stretch of the staging plane in order. The gather steps through the frame by
the direction's stride.

Counted with `perf stat -e cpu_atom/instructions/u,cpu_atom/cycles/u` in the
`seizurecheck-perf-profile` container, the command pinned to the efficiency cores with
`taskset -c 8-23`, `--threads 1`. Each run is listed with the load at its start, and the builds
ran in turn. Figures of 2026-11-15:

| Build | Instructions | Cycles (load) |
| --- | --- | --- |
| `main` | 1,126.6 billion | 414.4 (39), 433.3 (31), 423.1 (28), 424.9 (36), 445.7 (21), 449.0 (29) billion |
| stride gather alone | 1,090.5 billion | 375.6 (18), 423.7 (25), 408.0 (16) billion |
| line-by-line copy alone | 976.6 billion | 351.3 (22), 327.9 (23), 323.4 (21), 366.2 (16), 368.4 (23) billion |
| copy and stride gather | 940.5 billion | 313.3 (40), 318.0 (18), 276.5 (19), 278.9 (16), 306.8 (24), 335.4 (27), 357.0 (41) billion |
| copy and stride gather, `Line::pixel` from the stride | 941.3 billion | 339.6 (26), 350.1 (29) billion |

The instruction counts repeat to within 0.01%, but the cycles of one build move with the load by
up to 29%, so the instructions are the measure to compare. Copy and stride gather with
`Line::pixel` from the stride take 16.4% fewer instructions than `main`. The copy brings most of
it: 13.3% fewer on its own. The stride gather alone takes 3.2% fewer instructions than `main`, and
3.7% fewer on top of the copy, under the 5% bar. It stays because in three pairs of runs next to
each other it took 5.1%, 8.4% and 3.1% fewer cycles than the copy alone, each time at a load 3
to 18 higher than the run of the copy. Taking `Line::pixel` from the stride moves the count by
0.1%. In a profile of the copy and the gather, the copy holds 12.8% of the samples and the gather
15.9%.

Wall time on 24 threads, one run of each build in turn per round, with the load at the start of
each run. Figures of 2026-11-15:

| Clip | Round | `main` | copy and stride gather | with `Line::pixel` from the stride |
| --- | --- | --- | --- | --- |
| fast cuts | 1 | 29.5 s (12) | 27.9 s (20) | |
| fast cuts | 2 | 28.3 s (20) | 25.9 s (22) | |
| fast cuts | 3 | 27.1 s (20) | 27.9 s (20) | |
| fast cuts | 4 | 42.1 s (34) | | 35.2 s (31) |
| fast cuts | 5 | 64.9 s (25) | | 46.7 s (36) |
| fast cuts | 6 | 22.7 s (9) | | 22.4 s (8) |
| fast cuts | 7 | 22.6 s (9) | | 25.6 s (9) |
| forest, 3840 by 2160, 60 fps | 1 | 300.4 s (25) | | 249.0 s (36) |

On 24 threads the steps on the analysis thread decide most of a frame's time. At a load of 8 to 9,
in rounds 6 and 7, the change shows no gain beyond the spread between rounds there. The user CPU
time of the fast cuts clip went from 121.4 to 122.9 s on `main` to 115.4 to 117.7 s in rounds 1 to
3, from 126.0 and 135.0 s to 118.4 and 125.2 s in rounds 4 and 5, and from 108.7 and 113.9 s to
106.4 and 109.2 s in rounds 6 and 7. On the forest clip it went from 979.9 to 915.2 s. Peak memory
is 1,100 to 1,105 MiB on both on the fast cuts clip, and 4,865 MiB on `main` against 4,859 MiB on
the forest clip. Every report is the same as on `main`.

Gathering a group's 16 lines a step at a time across the lines, so that one step reads pixels
next to each other, took 5.7% more instructions than the copy and the stride gather. Its cycles
were the same, 279.4 billion at a load of 21 against 278.9 at a load of 16, so it was dropped.

### The edges of eight lines are found without a branch

The search for patterns takes 8 lines at once through 8 samples each. Where only one or two of them
may cross an edge there, it follows each alone. Where three or more may, one pass over the 64
samples now finds every edge of all 8 lines, as a mask of 64 bits, and a loop over that mask adds
them (`find_crossings_step8_q` and `take_crossings_step8_q` in `pattern/scan_q.rs`). Before, a pass
found the first edge of each line, and lines that might have another were followed sample by sample.
Where the edges lie is hard to predict, so the pass has no branch. A line still leaves the eight
where only the exact luminance decides whether a change is large enough, and where the two rules
read the line differently.

Processor time of the whole check with all six rule sets, 4 threads and `--memory 17GB`, on GitHub's hosted Linux
runners (`ubuntu-26.04`) on 27 December 2026, against [state 5](#states-of-the-code-between-070-and-100) with
[#1172](https://github.com/martinfrancois/seizurecheck/pull/1172). Each clip had 24 pairs of runs with the order
changed from pair to pair. The JSON and HTML reports and the exit codes were equal in every pair:

| Clip | Change | Standard error |
| --- | ---: | ---: |
| `big-buck-bunny-fast-cuts-1080p30.mp4` | -2.57% | 0.18 |
| `tears-of-steel-bridge-daylight.mov` | -1.86% | 0.43 |
| `tears-of-steel-street-pan.mov` | -2.30% | 0.09 |

Instructions, counted with Valgrind, fell by 1.2% on `big-buck-bunny-fast-cuts-1080p30.mp4` and by
1.3% on `tears-of-steel-bridge-daylight.mov`.

On video with less fine detail the gain is smaller. Ten one-minute passages of a feature film in HD ran
with each program in turn, both reports, 4 threads on 4 reserved processors of an Intel Core Ultra 9 285
and `--memory 17GB`, on 27 December 2026. Other work disturbed the first round: two runs of one program
differed by up to 31%, and its mean of -4.7% (standard error 1.5) says little. In the calm second round
they differed by 0.3% in the median. There the processor time fell by 0.86% (standard error 0.22 over the
passages) and the elapsed time by 0.75% (0.19). One passage took 0.3% more. The reports were the same in
all 80 runs.

What was tried before it:

* The first pass also built the edge and the new bounds of each line: 0.6% and 0.3% fewer
  instructions on `tears-of-steel-bridge-daylight.mov` and `big-buck-bunny-fast-cuts-1080p30.mp4`. Not
  timed.
* All 8 lines went through the samples together and stopped at each sample with an edge to add it:
  2.8% and 2.0% fewer instructions on the same clips, but no gain in processor time that stood out
  from the spread of the runs.
* The present pass, compiled once more for rule sets without a bright limit: the compiler built that
  copy without vector instructions, and the whole check of `tears-of-steel-bridge-daylight.mov` took
  15.1% more instructions. The pass therefore reads the limit while it runs. After a change here or a
  new compiler, check in the machine code that the pass is still made of vector instructions.

### Integral images are overwritten, not cleared

Every integral image was cleared to 0 on the analysis thread before the bands counted it, a pass
over the whole image while the threads waited. In a profile of the `seizurecheck` command on 24
threads, at a load of about 40, of a local build that also ran the pattern detector's per-pixel
steps on bands, 54% of the analysis thread's samples were in the C library's routine that
fills memory. The profile does not name its callers. Clearing the integral images is one such fill
on that thread. Now only the first row of sums is set to 0. The bands write every other sum, the
first of each row included.

The CPU time of the analysis thread, read from `/proc` while the command ran, on the fast cuts clip
of Big Buck Bunny (242 frames of 1920 by 1080, all six rule sets, `--threads 24`): `main` at
28eee44 and this change in turn, with the load at the start of each run. Figures of 2026-11-16:

| Round | `main` | integral images overwritten |
| --- | --- | --- |
| 1 | 13.29 s (43) | 9.74 s (35) |
| 2 | 10.95 s (33) | 9.85 s (27) |
| 3 | 10.85 s (23) | 9.94 s (23) |

The fastest run takes 10% less on the analysis thread, and round 3, at the same load, 8% less. The
user CPU time of all threads was 127.8 to 137.8 s on `main` and 127.4 to 127.5 s with the change.
Wall time at these loads was 57.5, 31.5 and 32.2 s on `main` and 30.5, 31.6 and 28.9 s with the
change, within the spread between rounds. Peak memory is 1,127 to 1,130 MiB on `main` and 1,128 to
1,131 MiB with the change. On the forest clip at 3840 by 2160 and 60 frames per second, one run of
each, too few to show a gain, the analysis thread took 90.7 s on `main` (load 37) and 78.8 s with
the change (load 22), and peak memory was 4,930 and 4,929 MiB. Every report is the same as on
`main`.

### The pattern detector's passes over every pixel on bands

[ADR 0182](adr/0182-the-pattern-detectors-per-pixel-steps-run-on-the-bands.md) moves three of the
pattern detector's passes over every pixel onto the bands: the first and last frame of each
pattern pixel and the pattern area's tile sums (first commit), and the counts of the pattern's
motion (second commit). All runs are of the `seizurecheck` command with all six rule sets, built in the
CI image from `main` at 28eee44 and from each commit, and run in turn. Rounds 1 to 3 and the runs
on 16 and 8 threads are of the commits before the review, which then gathered the three steps'
counts per band into one type; round 4 and the longer clips are of the commits after it. The CPU
time of the analysis thread is read from `/proc` while the command runs. The load is at the start
of each run.

The fast cuts clip of Big Buck Bunny (242 frames of 1920 by 1080), `--threads 24`. Figures of 2026-11-16:

| Round | `main` | first commit | both commits |
| --- | --- | --- | --- |
| 1 | 14.01 s (27) | 10.59 s (33) | 7.22 s (49) |
| 2 | 18.04 s (57) | 13.15 s (51) | 7.70 s (50) |
| 3 | 17.19 s (46) | 11.03 s (39) | 6.81 s (37) |
| 4 | 10.06 s (12) | 6.41 s (15) | 6.68 s (15) |

The same clip on fewer threads, `main` against both commits. Figures of 2026-11-16:

| Threads | Round | `main` | both commits |
| --- | --- | --- | --- |
| 16 | 1 | 13.82 s (38) | 5.08 s (33) |
| 16 | 2 | 12.64 s (29) | 8.41 s (30) |
| 16 | 3 | 19.29 s (45) | 7.48 s (51) |
| 8 | 1 | 13.56 s (53) | 5.23 s (42) |
| 8 | 2 | 12.22 s (36) | 4.83 s (29) |
| 8 | 3 | 10.48 s (26) | 4.57 s (23) |

On every thread count the analysis thread takes about half as long or less. Wall time follows it
where the load lets it show: on 8 threads 41.8, 30.7 and 25.0 s on `main` against 24.8, 21.8 and
20.5 s, at the loads in the table. On 24 threads the wall times spread from 15.9 to 102.2 s with
the load, wider than any change between builds. The user CPU time of all threads stays within the
spread between rounds: 142.1 to 160.1 s on `main` against 152.1 to 165.5 s with both commits on 24
threads in rounds 1 to 3, and 99.8 to 118.0 s against 102.9 to 113.4 s on 8 threads.

One run each on 24 threads of two longer clips, `main` against both commits. Figures of 2026-11-16:

| Clip | Analysis thread | Wall time | Peak memory |
| --- | --- | --- | --- |
| meadow, 1920 by 1080 | 30.51 s (21) against 15.19 s (47) | 113.6 s against 171.9 s | 1,301 against 1,306 MiB |
| forest, 3840 by 2160 | 90.74 s (37) against 28.93 s (32) | 285.1 s against 214.1 s | 4,930 against 4,931 MiB |

On the forest clip, at a load of 37 against 32, the wall time is 25% shorter. On the meadow clip the
load more than doubled between the runs and the wall time is longer. A run of the commits before the
review at a load of 30 took 106.0 s, and 15.03 s on the analysis thread. Peak memory on the fast
cuts clip is 1,124 to 1,130 MiB on both. The user CPU time on the forest clip was 1,066.6 s on
`main`, and 1,022.6 s with both commits (1,069.7 s before the review). Every report is the same as
on `main`.

### One more frame for the 66 ms of a transition

[ADR 0194](adr/0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md)
compares a frame with one frame more than before: the frame before the oldest frame at most 66 ms
old. The analysis keeps that frame's code values and, per photometric model, its luminance and
saturated-red flag, 6 and 5 bytes per pixel, and every detection stage reads one sample more per
pixel.

Measured with `analysis_speed "all six"` at 1920 by 1080 and 30 frames per second on one thread,
on the commit before the change and with the change patched in. The machine was under other load,
so the table counts instructions in user mode with `perf stat` in place of time: a run of 40
frames minus a run of 10, divided by 30. The peak memory is that of the run of 40 frames. Figures of 2026-11-16:

| Content | Picture | Million instructions per frame before | After | Peak memory before | After |
| --- | --- | --- | --- | --- | --- |
| sRGB | still | 1,757.3 | +0.0% | | |
| sRGB | flashing | 4,701.7 | +2.5% | 624.4 MiB | 646.4 MiB |
| sRGB | noise | 8,059.6 | +6.0% | | |
| SDR video | pan | 5,939.1 | +0.5% | 791.6 MiB | 822.7 MiB |

SDR video has two photometric models where sRGB content has one, so it keeps 16 bytes per pixel
more against 11, which is the 31 MiB against 22. The figures of the sections above come from
builds before this change.

### Turning points for the broadcast rule sets

[ADR 0325](adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md)
gives ITU-R, Ofcom, ISO and NHK/JBA the turning-point stages of WCAG, luminance and red, next
to the detection and count within 66 ms they had, with a second set of run rings per rule set and
per-pixel counts of gradual red changes. The record's sections on cost and memory have the
figures. Against `main` at c6ae589c, the `seizurecheck` command on two clips at 1920 by 1080 and 1280
by 534 took 10.8% and 14.1% more instructions, 11.6% and 12.8% more time and up to 412 MiB more
memory, and `analysis_speed "all six"` took 2.1% to 32.2% more instructions per frame. The whole
forest clip at 3840 by 2160 peaked at 6,887 MiB in place of 5,242 MiB.

### The motion stage reads the edges of each tile's neighbourhood

[ADR 0167](adr/0167-a-tile-is-changing-when-the-edges-of-its-neighbourhood-turn.md) gives every
pattern pixel more to do: it counts the moves of the edges at its stripe's ends and reads what
the tiles at the ends of its stripe did. Per tile and frame the stage sums the counts of each
neighbourhood and tests them.

The first build did that the plain way, and it also read the level of the stripes at their
centres, which the review took out again (ADR 0167, "The level of the stripes that was not
adopted"). It failed `cargo xtask benchmark` against `main` at 237da41, three rounds at a load
of 21 before and 15 after. Figures of 2026-11-16:

| Measurement | Threads | `main` | First build | Of `main` |
| --- | --- | --- | --- | --- |
| `pattern_speed`, stripes, period 20 pixels | 1 | 86.3 ms | 187.8 ms | 218% |
| `analysis_speed`, all six, SDR video, pan | 1 | 446.5 ms | 586.0 ms | 131% |
| `analysis_speed`, all six, SDR video, pan | 4 | 138.8 ms | 178.7 ms | 129% |
| `pattern_speed`, uniform grey | 1 | 44.7 ms | 45.4 ms | 102% |
| `pattern_speed`, binary noise per pixel | 1 | 157.3 ms | 156.6 ms | 100% |

Four steps got most of it back. None changes a result: the reports of every build below are the
same byte for byte. The builds of this list still read the level of the stripes.

1. A byte per tile says what a pixel reads from it, a pixel reads its four tiles once for a turn
   and an agreement together, and when no tile of the frame has a bit, no pixel looks a tile up
   for it. A still pattern then looks up nothing.
2. The tile of a sample comes from two tables, one per column and one per row of the frame, in
   place of two divisions by the tile side.
3. The tile of the pixel itself comes from the same tables, once for its three counts, and the
   band is read by rows and columns without a division by the width.
4. The sums over each tile's neighbourhood are made once per frame from rows and columns of
   tiles, on the bands, in place of nine neighbours found by division for each sum.

The `seizurecheck` command under ITU-R BT.1702-3 alone, on one thread kept on one performance core,
user CPU time for 60 frames of 1920 by 1080 in which stripes with a period of 20 pixels pan by 2
pixels a frame over the whole frame, each build in turn per round, at a load of 8 to 17. Figures of 2026-11-16:

| Build | Round 1 | Round 2 | Round 3 |
| --- | --- | --- | --- |
| `main` | 6.99 s | 8.94 s | 9.43 s |
| first build | 12.06 s | 15.17 s | 15.36 s |
| with step 1 | 11.05 s | 12.53 s | 12.95 s |
| with steps 1 and 2 | 10.67 s | 10.53 s | 12.21 s |
| with steps 1 to 3 | 9.91 s | 10.31 s | 11.61 s |
| with all four | 9.72 s | 9.96 s | 10.34 s |

The load rose during round 1, so its later builds ran slower than its first. Step 4 shows in
the wall time on many threads, because the sums per tile run on the analysis thread: the
command with all six rule sets on 24 threads, three rounds in turn at a load of 18 to 20, took
9.8 to 10.6 s on the fast cuts clip on `main`, 11.1 to 11.4 s with steps 1 to 3 and 9.7 to
10.5 s with all four.

#### The rule as adopted

The measurements below are of the code of ADR 0167, without the level of the stripes and with
the edges counted per scan direction, against `main` at 8af6c8d, release builds of both, each in
turn per round.

The `seizurecheck` command as above, on three clips of 60 frames at 1920 by 1080, the fastest of
three or four rounds. Figures of 2026-11-16:

| Clip | `main` | ADR 0167 | More than `main` |
| --- | --- | --- | --- |
| stripes of 20 pixels that pan by 2 pixels a frame over the whole frame | 5.07 s | 5.67 s | 12% |
| stripes of 20 pixels that move to and fro by 3 pixels over the whole frame | 4.94 s | 5.45 s | 10% |
| still stripes of 20 pixels over 30.6% of the frame | 3.35 s | 3.32 s | none |

`cargo xtask benchmark`, three rounds at a load of 2 to 4. Figures of 2026-11-16:

| Example | Arguments | Threads | `main`, ms per frame | ADR 0167, ms per frame | Of `main` |
| --- | --- | --- | --- | --- | --- |
| analysis_speed | all six --content sRGB --picture still | 1 | 75.4 | 76.2 | 101% |
| analysis_speed | all six --content sRGB --picture flashing | 1 | 172.9 | 175.0 | 101% |
| analysis_speed | all six --content SDR video --picture pan | 1 | 264.8 | 279.3 | 105% |
| analysis_speed | all six --content PQ 10 bit --picture flashing red | 1 | 274.1 | 279.4 | 102% |
| analysis_speed | all six --content sRGB --picture still | 4 | 29.8 | 30.3 | 102% |
| analysis_speed | all six --content SDR video --picture pan | 4 | 113.3 | 122.7 | 108% |
| pattern_speed | --picture uniform grey | 1 | 28.7 | 30.0 | 105% |
| pattern_speed | --picture stripes, period 20 pixels | 1 | 64.7 | 64.6 | 100% |
| pattern_speed | --picture binary noise per pixel | 1 | 125.5 | 126.3 | 101% |
| pattern_speed | --picture binary noise per pixel | 4 | 42.2 | 43.0 | 102% |

The command with all six rule sets on 24 threads, on four clips of the real footage, two to four
rounds each and one of the forest clip, at a load of 2 to 23. Wall time and CPU time of all
threads are the fastest round, the memory the highest. Figures of 2026-11-16:

| Clip | Wall time, `main` against ADR 0167 | CPU time | Peak memory |
| --- | --- | --- | --- |
| fast cuts, 1920 by 1080, 30 fps | 9.3 s against 10.2 s | 127.7 s against 134.0 s | 1,132 against 1,105 MiB |
| fade to black, 1920 by 1080, 30 fps | 9.4 s against 10.5 s | 126.2 s against 135.9 s | 1,271 against 1,243 MiB |
| meadow, 1920 by 1080, 60 fps | 20.3 s against 21.8 s | 283.2 s against 289.0 s | 1,303 against 1,299 MiB |
| forest, 3840 by 2160, 60 fps | 73.6 s against 87.0 s | 1,003.3 s against 1,049.7 s | 4,929 against 4,784 MiB |

On footage the CPU time grows by 2% to 8% and the wall time by 7% to 18%, and the verdicts are
the same. The wall time grows more than the CPU time because the work per tile of the motion
stage, the sign tests and the sums over the window, runs on one thread while the others wait.
Counting the edges per scan direction is about half of it: on the fast cuts, in both orders,
the rule with the directions added together took 9.8 s and 138.4 s, this one 10.3 s and
139.3 s, and `main` 9.3 s and 132.9 s. The peak memory is no higher than that of `main`: the
window keeps 16 edge moves per tile and frame, those back and forward along each direction with
both kinds together, which is all a flow reads. Keeping all 32 raised the meadow clip by 40 MiB.
Skipping the sign tests of tiles whose neighbourhood moved no edge was measured and made no
difference.

What is left is the cost per pattern pixel of a pattern that moves, four tiles to look up where
all pixels of one stripe on one scan line read the same four, and the work per tile on one
thread.
[Issue 164](https://github.com/martinfrancois/seizurecheck/issues/164) has both.

### The reading of bounded flat stripes on bands

[ADR 0315](adr/0315-the-reading-of-bounded-flat-stripes-runs-on-the-bands.md) moves the reading of
bounded flat stripes of
[ADR 0281](adr/0281-count-observed-turns-of-bounded-flat-stripes.md) from the analysis thread onto
the bands. All runs are of builds in the CI image from `main` at a9614129 and from this change, in
the `seizurecheck-perf-profile` container, on 4 processors of the machine that no other work used.
Other work ran on the other 20, at loads of 13 to 30. Figures of 2026-12-01.

Where the cycles went: the cycles in user mode of `seizurecheck --threads 4 --json r.json
big-buck-bunny-fast-cuts-1080p30.mp4`, all six rule sets, 242 frames of 1920 by 1080, sampled
with `taskset -c 8-11 perf record -e cpu_atom/cycles/u -c 1000003` and split with
`perf report --sort pid`. The shares are of all cycles of the process. The same command with
`--threads 24`, still on the 4 processors, gives the analysis thread 11.8% on `main` and 3.4%
with the change, and took 75.2 s and 62.0 s from the first sample to the last, one run each. The
clips are those of the pinned media manifest: their SHA3-256 digests match it.

| Thread | `main` | This change |
| --- | --- | --- |
| The analysis thread | 12.2% | 3.2% |
| Each of the four threads of the bands | 21.2% to 22.2% | 23.8% to 24.3% |

The same two profiles by stage: each symbol counts for the module of the code it runs, and a step
that runs on the bands counts for the module that hands it out. `pattern::detector` holds the
reading of bounded flat stripes and the per-pixel steps of
[ADR 0182](adr/0182-the-pattern-detectors-per-pixel-steps-run-on-the-bands.md); `analysis` the
detection of transitions.

| Module | `main` | This change |
| --- | --- | --- |
| `pattern::scan` | 24.9% | 25.1% |
| `pattern::detector` | 10.2% | 11.4% |
| `pattern::still` | 10.3% | 10.8% |
| `flash::counting` | 10.7% | 10.2% |
| `pattern::frame_map` | 8.4% | 8.1% |
| `analysis` | 7.2% | 6.8% |
| `pattern::motion` | 7.9% | 6.7% |
| `flash::admission` | 5.5% | 5.9% |
| the C library | 3.3% | 2.9% |
| `analysis::stages` | 2.8% | 2.9% |
| `conversion` | 1.6% | 1.9% |
| `analysis::counting` | 1.4% | 1.6% |
| `pattern::area` | 1.4% | 1.3% |
| `flash::window` | 0.9% | 0.9% |
| `flash::balance` | 0.6% | 0.7% |

On `main`, 8.1% of all cycles were in the pattern detector's scan on the analysis thread.
`perf report --sort symoff` and `addr2line` on a build with line tables put nearly all of them in
the reading of the lines of this stage. With the change, what is
left on the analysis thread is led by clearing memory in the C library (1.9%), the densest window
of the flash count (0.7%) and the motion window's tracks (0.5%).

Two rounds, each build in turn. The instructions are those in user mode, the fewer of the two
rounds, and they spread by less than 0.01% between rounds. The processor time is the task clock of
all threads.

| Run | Instructions, `main` | This change | Processor time, `main` | This change | Wall time, `main` | This change |
| --- | --- | --- | --- | --- | --- | --- |
| fast cuts, 4 threads | 1,875.6 billion | 1,887.4 billion (+0.63%) | 175.8 and 166.9 s | 186.5 and 159.0 s | 64.5 and 61.2 s | 56.1 and 47.1 s |
| forest at 3840 by 2160, first 2 s, 4 threads | 4,019.5 billion | 4,044.9 billion (+0.63%) | 404.6 and 408.8 s | 377.9 and 381.6 s | 137.6 and 139.0 s | 106.7 and 107.1 s |
| `analysis_speed` all six, sRGB flashing, 60 frames, 1 thread | 424.73 billion | 424.76 billion (+0.008%) | 22.4 and 22.8 s | 17.7 and 19.9 s | | |
| `analysis_speed` all six, PQ flashing red, 1 thread | 665.23 billion | 665.26 billion (+0.005%) | 34.3 and 32.5 s | 26.6 and 31.2 s | | |
| `analysis_speed` all six, SDR video pan, 1 thread | 642.62 billion | 642.80 billion (+0.029%) | 49.8 and 44.1 s | 40.4 and 43.6 s | | |
| `analysis_speed` all six, sRGB noise, 1 thread | 821.20 billion | 823.86 billion (+0.33%) | 92.8 and 84.2 s | 78.5 and 80.7 s | | |
| `pattern_speed` stripes, period 20 pixels, 30 frames, 1 thread | 104.04 billion | 104.05 billion (+0.010%) | 6.9 and 5.9 s | 5.9 and 5.9 s | | |
| `pattern_speed` binary noise per pixel, 30 frames, 1 thread | 109.47 billion | 109.69 billion (+0.20%) | 12.2 and 9.8 s | 10.7 and 10.3 s | | |

In each round the wall time is 13% and 23% shorter on the fast cuts and 22% and 23% shorter on
the forest clip. The processor time of the forest clip is lower in both rounds; that of the fast
cuts is higher in the first round and lower in the second. The change adds two hand-outs per
detector and frame and a look-up of the columns that turned; the instruction counts do not
separate the two. On one thread the processor times in the table differ by up to 22% between the
builds although the instructions differ by 0.33% or less, and by up to 24% between the two rounds
of one build. The benchmark below, the fastest of 3 rounds of each build, puts the two within 2.5%
of each other on one thread. The peak memory is 1,259 to 1,261 MiB on the fast cuts and 5,016 to 5,019 MiB on the
forest clip for both builds. The JSON reports of these runs are the same bytes on both builds.

The builds were `ci/run cargo build --locked --release -p seizurecheck-cli -p seizurecheck-core --example
analysis_speed --example pattern_speed --bins` on each commit, each run behind `taskset -c 8-11`.
A first version had each band walk the runs of every column: 1.18% more instructions than `main`
on the fast cuts and 2.06% more on the noise frame of `pattern_speed`, against 0.63% and 0.20% for
this one.

`cargo xtask benchmark` of the same two builds, on the same 4 processors:

| Example | Arguments | Threads | `main`, ms per frame | This change, ms per frame | Change / `main` |
| --- | --- | --- | --- | --- | --- |
| analysis_speed | all six --content sRGB --picture still | 1 | 133.2 | 134.2 | 101% |
| analysis_speed | all six --content sRGB --picture flashing | 1 | 397.5 | 394.8 | 99% |
| analysis_speed | all six --content SDR video --picture pan | 1 | 673.8 | 674.9 | 100% |
| analysis_speed | all six --content PQ 10 bit --picture flashing red | 1 | 591.0 | 591.3 | 100% |
| analysis_speed | all six --content sRGB --picture still | 4 | 62.3 | 59.8 | 96% |
| analysis_speed | all six --content SDR video --picture pan | 4 | 255.5 | 249.9 | 98% |
| pattern_speed | --picture uniform grey | 1 | 53.5 | 52.2 | 98% |
| pattern_speed | --picture stripes, period 20 pixels | 1 | 167.7 | 168.0 | 100% |
| pattern_speed | --picture binary noise per pixel | 1 | 294.6 | 298.9 | 101% |
| pattern_speed | --picture binary noise per pixel | 4 | 165.2 | 103.6 | 63% |

The pattern check of the noise frame on 4 threads takes 37% less time. The reading itself still
takes 9.4% of all cycles on the fast cuts, now spread over the threads.

### Starting expensive bands first

[Issue 685](https://github.com/martinfrancois/seizurecheck/issues/685) asks if starting the costly
16-row bands first saves time. The last two columns give three figures each, in this order.
Rayon gets the bands in picture order, Rayon gets them sorted by descending cost, or workers
take the next band from a locked queue in that sorted order. Each band starts with a score of
zero. After each frame, average its old score with its elapsed time capped at 12 ms. Both
schedules that rank bands restore picture order before combining the results, as
[ADR 0124](adr/0124-work-on-a-frame-runs-in-bands-of-16-rows.md) requires.

| Clip | Mean rank correlation | Worker wait, ms | Whole command, s |
| --- | ---: | ---: | ---: |
| Two stills | 0.33 | 0.10 / 0.10 / 0.09 | 0.522 / 0.516 / 0.527 |
| Fixed strip | 0.38 | 1.32 / 0.92 / 0.92 | 0.926 / 0.963 / 0.921 |
| Moving strip | 0.40 | 2.11 / 2.20 / 2.21 | 1.483 / 1.488 / 1.506 |
| Talk | 0.73 | 0.72 / 0.71 / 0.58 | 1.490 / 1.490 / 1.480 |
| Flash | 0.46 | 0.72 / 0.70 / 0.53 | 1.468 / 1.465 / 1.461 |
| Busy | 0.64 | 1.40 / 1.18 / 0.91 | 5.365 / 5.321 / 5.364 |

A shorter wait did little for the whole command. Across the three *Dominion* clips, the median
round took 8.306 s in picture order, 8.283 s sorted and 8.302 s queued. Both alternatives lost
to picture order in round two. The 23 ms and 4 ms differences between medians fall within the
70 ms spread of the picture-order rounds. Keep the existing schedule.

The trace covered 139 dispatches per clip in the fused flash stage. The correlation is the mean
Spearman correlation of band times across 138 consecutive frame pairs in picture order.
Wait is the median interval between each participating worker's last band and the last band
on the frame, less any overlap with its pattern checks. It includes scheduling delays. The
last band had eight rows.

The trial used a temporary release build of the
[full-film work](https://github.com/martinfrancois/seizurecheck/issues/584) based on `9c2b7f61`,
Linux x86-64-v3 on a Core Ultra 9 285, all six rule sets and 24 threads. For each of the
three *Dominion* clips, use the stream-copy commands in issue 685. All inputs had 140 frames
at 1920 by 1080 and 25 fps. The two stills held navy for 70 frames and teal for 70. The strip
clips overlaid FFmpeg's `testsrc2` at 1920 by 96 on that background, at row 944 or at row
`16*mod(4*n,62)` for frame `n` starting at zero.

Each trial ran `seizurecheck --threads 24 --json out.json --html out.html "$input"` in a
fresh directory. Wall times are medians of three runs without tracing, rotating
the starting schedule each round. All 72 runs including traces matched the corresponding
picture-order JSON, HTML and exit code. The trace also checked band order before combining
the results.

### Memory per pixel

[Issue 54](https://github.com/martinfrancois/seizurecheck/issues/54) measured up to 2.5 GB for an
analysis of 3840 by 2160 frames. The change of
[ADR 0302](adr/0302-a-3840-by-2160-analysis-under-the-pattern-rule-sets-stays-above-1-gb.md) lets
the pattern detectors share the planes that each one sets in full from its own state, packs a
pattern track into 8 bytes, and takes 8 and 4 bytes per pixel off two states of WCAG's flash
stages. Every report below is the same byte for byte before and after.

The `seizurecheck` command with `--threads 4`, kept to four processors, release builds of `main` at
e5e5ab2e and of the change, one after the other per line, in a container on the machine above,
shared with other work.
The peak memory is the process's peak resident set, in MiB. The inputs are animated PNG files of
8-bit sRGB at 30 frames per second, 60 frames at 1920 by 1080 and 40 at 3840 by 2160: black and
saturated red frames in turn, and still upright white and black stripes with a period of 8
pixels. Figures of 2026-11-30:

| Rule sets | Red flashes, 1080, before | After | Stripes, 1080, before | After | Red flashes, 2160, before | After | Stripes, 2160, before | After |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| ITU-R BT.1702-3 | 474 | 458 | 382 | 366 | 1,759 | 1,720 | 1,393 | 1,330 |
| Ofcom | 506 | 490 | 381 | 366 | 1,862 | 1,823 | 1,370 | 1,282 |
| WCAG 2.3.1 | 443 | 420 | 287 | 264 | 1,698 | 1,627 | 1,044 | 954 |
| ISO 9241-391 | 475 | 459 | 382 | 367 | 1,759 | 1,673 | 1,370 | 1,330 |
| Trace proposal | 336 | 336 | 156 | 163 | 1,247 | 1,247 | 566 | 572 |
| NHK/JBA | 531 | 516 | 396 | 374 | 1,988 | 1,902 | 1,378 | 1,338 |
| the four with a pattern rule | 792 | 689 | 585 | 488 | 2,926 | 2,539 | 2,082 | 1,693 |
| all six | 1,209 | 1,082 | 733 | 613 | 4,619 | 4,136 | 2,651 | 2,191 |

The first 2 seconds of the forest clip of Big Buck Bunny, 3840 by 2160, H.264, SDR video at 60
frames per second, with the same command. Figures of 2026-11-30:

| Rule sets | Before | After |
| --- | --- | --- |
| ITU-R BT.1702-3 | 1,899 | 1,836 |
| Ofcom | 2,026 | 1,962 |
| WCAG 2.3.1 | 1,823 | 1,728 |
| ISO 9241-391 | 1,899 | 1,835 |
| Trace proposal | 794 | 794 |
| NHK/JBA | 2,117 | 2,054 |
| the four with a pattern rule | 4,565 | 3,852 |
| all six | 5,827 | 5,017 |

Each of the two WCAG changes measured alone, on the stripes at 1920 by 1080 under WCAG: the
extrema without their copy of the frame before took the peak from 287.1 to 271.8 MiB, 7.7 bytes
per pixel, and the leg with one byte of flags from 272.1 to 264.0 MiB, 4.1 bytes per pixel. On the
red flashes the peak moves by several MiB from build to build, and the two together took it from
442.7 to 419.3 MiB.

The Trace proposal runs no code that changed. Its stripes at 1920 by 1080 peaked at 156 and
163 MiB in this table, and at 163.0 and 162.8 MiB before and 162.8 and 162.9 MiB after in two more
rounds, so its differences are those of the peak from run to run. The instructions in user mode,
counted with `perf stat` for the whole command, changed by -5% to +2.2% per line of the generated
inputs. On the forest clip that follows they rose by 0.5% to 4.0%. The 4.0% is the Trace
proposal's, which runs no code that changed, so the count of the whole command on that clip moves
by that much from run to run. On a still picture under WCAG alone,
`analysis_speed` counted 0.6% more instructions after, 29.11 against 28.93 billion for 60
frames, in a time of 1.86 to 1.90 s against 1.89 to 1.98 s over three rounds each, and 0.2% fewer
on flashes, 4.58 to 4.59 s against 4.64 to 4.88 s.

The two pattern tests of 3840 by 2160 under the four rule sets with a pattern rule, as
`tests/pattern/support.rs` analyses them, on four threads, with `MALLOC_MMAP_THRESHOLD_=131072` as
`cargo test` sets it. The peak includes about 98 MiB that the test's pattern set and frames take
before the analysis starts. Two rounds each, figures of 2026-11-30:

| Test | Peak before | After | Instructions before | After |
| --- | --- | --- | --- | --- |
| `uhd-period-6` | 1,580 MiB | 1,192 MiB | 277.3 billion | 276.7 billion |
| `uhd-period-8` | 1,800 MiB | 1,412 MiB | 426.2 billion | 425.8 billion |

The same at 1920 by 1080 with `pairs-6`, still stripes, peaked at 480 and 383 MiB on sRGB content
and 695 and 516 MiB on SDR video, and with `flash-pattern-30`, a flashing pattern, at 690 and
593 MiB on sRGB content and 978 and 799 MiB on SDR video.

What the stages hold per pixel at 30 frames per second, counted from the code. A stage that a
selection does not run holds nothing, and rule sets share a stage where their parameters are the
same ([ADR 0123](adr/0123-rule-sets-share-a-counting-stage-while-their-runs-are-the-same.md)).

| Stage | Planes | Bytes per pixel |
| --- | --- | --- |
| The frame | packed R'G'B', 16 bits per sample | 6 |
| Code values | R'G'B' of 3 frames, 16 bits per component, 8 bits for 8-bit video ([ADR 0323](adr/0323-the-code-values-of-8-bit-video-are-kept-in-8-bits.md)) | 18, 9 for 8-bit video |
| Photometry, per photometric model | luminance of 3 frames (32 bits) and saturated-red flags of 3 frames (8 bits) | 15 |
| Detection, per stage | transitions | 1, and 4 more for the luminance of NHK/JBA's transitions |
| Adjacent extrema of WCAG and of the four broadcast rule sets | the lowest and highest luminance since a turn, with the direction in their free bits | 8, 12 after ADR 0302, 20 before |
| Gradual red of WCAG and the four broadcast rule sets, single channel | a leg: origin (16 bits), two frames (32 bits each), the channel and one byte of flags | 12, 16 before |
| Gradual red, red share | two colours (3 times 16 bits each), three frames (32 bits each) and the phase | 28, 22 for 8-bit video |
| Gradual red, per reading, once it records a transition | the number of the pixel's list of transitions, in a table that pixels with the same list share ([ADR 0570](adr/0570-pixels-that-turned-together-share-one-red-history.md)) | 4 and the table, 56 before, 88 before under NHK/JBA |
| Gradual red, red share, at a pixel that the unbroken reading follows ([ADR 0500](adr/0500-red-transitions-are-counted-a-second-time-without-starting-again.md)) | the pixel number, a colour, two frames and a direction; the number of the list again, for every pixel, while the readings differ | 20 at the followed pixels, and 4 |
| Counting, per stage, once it has seen a transition | the newest runs and the last transition: in bit slices where frames are analysed in groups and the width is a multiple of 64 ([ADR 0680](adr/0680-groups-of-frames-count-windows-of-up-to-44-frames-in-bit-slices.md)), otherwise 7 ring places, 11 for NHK/JBA, of 32 bits each | 10 in bit slices. Otherwise 34, or 50 for NHK/JBA, and on top of that 8 for Ofcom's leading edges and 4 for ITU-R and Ofcom once a pixel is over the count |
| Admission, per counting stage | admitted transitions | 1 |
| Windows of WCAG and the Trace proposal | three integral images, shared | 12 |
| NHK/JBA's relaxed tier | strength of the newest runs (32 bits twice) and a flag | 9, twice with the count within 66 ms beside the turning points |
| Pattern detectors | The planes each detector holds and the planes they share | [Current counts](architecture/pattern-model.md#cost). Before ADR 0302, 79 per detector and 6 shared. Between ADR 0302 and ADR 0326, 38 per detector and 39 shared |

The measurements agree with the counts. Under WCAG alone the peak fell by 23.7 MiB at 1920 by
1080 on stripes, 12 bytes per pixel. On the stripes at 1920 by 1080, a selection with one pattern
detector fell by 15 MiB, 8 bytes per pixel, the four rule sets with a pattern rule, which have two
detectors on sRGB content, by 97 MiB, 49 bytes per pixel, and all six by 120 MiB, those 49 and
WCAG's 12. The forest clip, SDR video, fell by 713 MiB under those four rule sets, 90 bytes per
pixel, what three detectors save. At 3840 by 2160 the single rule sets moved by 5 to 11 bytes per pixel
around the 8, as the peak of a run moves.

Two stages added to the pattern check and to WCAG before this change hold part of the rest. The
stillness stage of
[ADR 0292](adr/0292-turns-and-returns-do-not-count-where-the-stripes-are-shown-unchanged.md)
holds 7 bytes per pixel and detector, and the record measured 79 MB more on its encode at 1920 by
1080. The red-share state of WCAG's gradual red in
[ADR 0291](adr/0291-wcag-red-transitions-run-between-turning-points-of-the-red-share.md) holds 28
bytes per pixel, about 58 MB at 1920 by 1080. Its phase in the free top bits of its frame numbers
would take it to 24 bytes, but the phase needs 3 bits and a frame number leaves 2, so it would be
split over two of them. That was not tried.

Since
[ADR 0325](adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md)
the four broadcast rule sets hold the adjacent extrema and both gradual red readings too, and count
within 66 ms beside the turning points. On a still picture that is 81 bytes per pixel more under
the four: 24 for two stages of extrema, 12 and 28 for the gradual red, 8 for more transitions and
origins, and 9 for NHK/JBA's second relaxed tier. With that change the pattern tests of 3840 by
2160 peaked at 1,733,944 and 1,959,928 kB, and the whole forest clip at 3840 by 2160 at 6,887 MiB in
place of 5,242 MiB. On 2026-12-25 the pattern tests peaked at 739,696 and 994,500 kB, and at 528,112
and 782,892 kB without NHK/JBA ([ADR 0571](adr/0571-what-the-flash-stages-still-hold-per-pixel.md)). Where pixels flash, the run rings of both readings add more: red flashes of SDR video
at 3840 by 2160 under all six peaked at 7,112 MiB in place of 4,597 MiB in `analysis_speed`.
[Issue 54](https://github.com/martinfrancois/seizurecheck/issues/54) collects what could take it
back.

### Calm video and the later count of stripes

The search for patterns first reads a part of the lines of most frames that are analysed in groups. Stripes
that the coherence and the checkerboard test drop can be on the lines left out, so a frame keeps its
luminance until the next frame that is read in full, at most half a second later. If that one has too many
dropped pixels, the frames before it are counted exactly. Frames on which the search found nothing were left
out of that, and the warning for an uncounted pattern could start too late
([issue 1110](https://github.com/martinfrancois/seizurecheck/issues/1110)). Since they are kept too, calm
video holds more memory. Video with more detail kept its frames before and holds what it held.

Figures of 2026-12-26 on GitHub's Linux runners with 4 processors and 16 GB, release builds without and with
the change. The first table is of the code of version 0.7.1. The calm clips were drawn as H.264 without loss,
in 8-bit 4:2:0 with BT.709 colours, 2.5 seconds each. *Shapes* are two rectangles and a disc, each in one
grey, that move over a flat ground. *Wall* is light that moves slowly over a wall with one bright rectangle.
The detailed clips are 2.5 seconds of Big Buck Bunny at the same size and rate, the fast cuts at 1920 by 1080
and the forest at 3840 by 2160.

The command was `seizurecheck --threads 4 --memory <limit> --rule-set ofcom --no-html --json out.json
clip.mp4`, also with 24 threads and without `--rule-set ofcom`. `<limit>` was a little more than the memory from
which the full parallel pass starts. Medians of three peaks at 1920 by 1080, in GB:

| Rule sets | Frames per second | Threads | Shapes, before | After | Wall, before | After | Detailed clip, after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Ofcom | 25 | 4 | 0.50 | 0.54 | 0.50 | 0.55 | 0.67 |
| Ofcom | 25 | 24 | 0.52 | 0.56 | 0.53 | 0.57 | 0.72 |
| Ofcom | 30 | 4 | 0.63 | 0.72 | 0.65 | 0.70 | 0.95 |
| Ofcom | 30 | 24 | 0.66 | 0.76 | 0.68 | 0.72 | 0.97 |
| all six | 25 | 4 | 1.28 | 1.29 | 1.25 | 1.26 | 1.71 |
| all six | 25 | 24 | 1.31 | 1.32 | 1.28 | 1.29 | 1.75 |
| all six | 30 | 4 | 1.71 | 1.71 | 1.70 | 1.70 | 2.33 |
| all six | 30 | 24 | 1.83 | 1.83 | 1.81 | 1.81 | 2.46 |

Under all six rule sets the peak hardly moves here, probably because another part of the analysis sets it. At 30
frames per second it seems to come after the first second: there frames are no longer grouped, and none is kept.

The next table is of a state on the way to version 1.0.0. It has the longer groups of [issue
1019](https://github.com/martinfrancois/seizurecheck/issues/1019) and the small parallel pass of [issue
1063](https://github.com/martinfrancois/seizurecheck/issues/1063). With the longer groups, video at 30 frames
per second is grouped throughout, not only in its first second. Of the two parallel passes the small one holds
less, so the kept frames show more. `<limit>` was a little more than the memory from which that pass starts:

| Rule sets | Picture and frames per second | Threads | Shapes, before | After | Wall, before | After | Detailed clip, after |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Ofcom | 1920 by 1080, 25 | 4 | 0.39 | 0.46 | 0.39 | 0.46 | 0.69 |
| Ofcom | 1920 by 1080, 25 | 24 | 0.42 | 0.49 | 0.42 | 0.49 | 0.74 |
| Ofcom | 1920 by 1080, 30 | 4 | 0.38 | 0.47 | 0.38 | 0.46 | 0.68 |
| Ofcom | 1920 by 1080, 30 | 24 | 0.41 | 0.50 | 0.41 | 0.49 | 0.75 |
| Ofcom | 3840 by 2160, 30 | 4 | 2.32 | 2.31 | 1.42 | 1.76 | 2.70 |
| Ofcom | 3840 by 2160, 30 | 24 | 2.41 | 2.41 | 1.52 | 1.83 | 2.95 |
| all six | 1920 by 1080, 25 | 4 | 0.86 | 0.99 | 0.84 | 0.97 | 1.49 |
| all six | 1920 by 1080, 25 | 24 | 0.87 | 1.02 | 0.85 | 0.99 | 1.56 |
| all six | 1920 by 1080, 30 | 4 | 0.87 | 1.02 | 0.85 | 1.00 | 1.50 |
| all six | 1920 by 1080, 30 | 24 | 0.88 | 1.03 | 0.85 | 1.00 | 1.56 |
| all six | 3840 by 2160, 30 | 4 | 4.92 | 4.92 | 3.24 | 3.77 | 5.72 |
| all six | 3840 by 2160, 30 | 24 | 5.00 | 5.00 | 3.20 | 3.77 | 6.09 |

The growth was 0.15 GB at most at 1920 by 1080 and 0.57 GB at 3840 by 2160. The small pass started
from 1.52 GB under Ofcom and 4.08 GB under all six at 1920 by 1080, and from 5.59 and 15.84 GB at 3840 by 2160.
Since [ADR 0661](adr/0661-the-musl-programs-allocate-with-mimalloc.md) it is 1.58, 4.14, 5.84 and 16.09 GB. The
estimates for typical video are 0.88, 2.51, 3.02 and 9.57 GB, in the same order, all of them with the flash maps that
a JSON report brings. In every run, in the full pass too, the calm clips stayed below these and below the detailed
clip.

At 60 frames per second nothing changes, because frames are not grouped at that rate and none is read in part.
Calm clips at 1920 by 1080 held as much as before.

The reports and exit codes were the same without and with the change. Instructions, counted with
`valgrind --tool=cachegrind` on 4 threads, changed by at most 0.01% on ordinary, striped and calm video at 1920
by 1080.

### The red check and the kept frames

A clip with coloured flashing in nearly every frame took many times longer with much memory than
with little ([issue 956](https://github.com/martinfrancois/seizurecheck/issues/956)). The cause was
the exact check of red changes. For each frame it walked every pixel back through all frames in
memory, and more memory keeps more of them. The proof was a generated clip of 220 frames, 320 by
180, with 128 kept frames and four threads. Each change alone made it faster, with the same
results:

| Change to the check | Time | Pixels read while walking back |
| --- | ---: | ---: |
| none | 48.4 s | 1,517 million |
| walks back at most 26 frames before the counting window | 23.6 s | 575 million |
| left out close behind a frame that needs the exact Level 2 run | 13.5 s | 423 million |
| both | 6.6 s | 137 million |

The fix has both parts
([ADR 0650](adr/0650-the-red-check-looks-back-a-limited-way.md)). The clips below have 360 frames
of 320 by 180 at 24 frames per second, as H.264, with blue and red in blocks that change into each
other over six frames. All six rule sets were checked, once per line, on the machine above,
shared with other work. `main` was b3ac06d2. Processor time is user and system time together. On 4
threads the command never sets aside extra memory for kept frames, so those lines only show that
nothing got slower. Figures of 2026-12-25:

| Clip | Threads | `--memory` | `main`, wall | Processor | With the fix, wall | Processor |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| flashes from the start | 4 | 600MB | 1.9 s | 6.0 s | 1.9 s | 6.1 s |
| | 4 | 4000MB | 1.1 s | 3.6 s | 1.1 s | 3.5 s |
| | 8 | 600MB | 1.4 s | 6.5 s | 1.3 s | 6.5 s |
| | 8 | 4000MB | 31.2 s | 199.2 s | 0.8 s | 3.4 s |
| | 12 | 600MB | 1.5 s | 7.5 s | 1.6 s | 7.7 s |
| | 12 | 4000MB | 29.5 s | 204.0 s | 0.8 s | 3.6 s |
| flashes after a still picture | 4 | 600MB | 1.7 s | 5.6 s | 1.8 s | 5.7 s |
| | 4 | 4000MB | 0.7 s | 2.1 s | 0.7 s | 2.1 s |
| | 8 | 600MB | 1.4 s | 6.6 s | 1.5 s | 6.7 s |
| | 8 | 4000MB | 19.1 s | 119.9 s | 0.7 s | 3.0 s |
| | 12 | 600MB | 1.9 s | 7.2 s | 1.8 s | 7.2 s |
| | 12 | 4000MB | 17.4 s | 120.6 s | 0.4 s | 2.9 s |
| flashes after a black picture | 4 | 600MB | 1.7 s | 5.8 s | 1.8 s | 5.9 s |
| | 4 | 4000MB | 0.7 s | 2.1 s | 0.7 s | 2.2 s |
| | 8 | 600MB | 1.4 s | 6.6 s | 1.5 s | 6.6 s |
| | 8 | 4000MB | 19.2 s | 116.6 s | 0.7 s | 2.9 s |
| | 12 | 600MB | 0.8 s | 6.4 s | 0.7 s | 6.3 s |
| | 12 | 4000MB | 11.8 s | 112.6 s | 0.4 s | 2.9 s |

The wall time of the same program varies here with the other work on the machine. The instructions
that valgrind counted do not. For the clip that flashes after a still picture, on 8 threads:

| `--memory` | `main` | With the fix |
| ---: | ---: | ---: |
| 600MB | 83.5 billion | 83.5 billion |
| 4000MB | 529.9 billion | 36.8 billion |

The JSON reports of each clip were the same in every run. At 640 by 360 with 600 frames, `main`
did not finish within 120 s on 8 threads from 2100MB on. With the fix it took 3.1 s with 2100MB
and 2.8 s with 6000MB.

Ordinary clips take the same time as before. These are clips of the
[real footage](reference-set/real-footage.md) on 8 threads with 6000MB:

| Clip | `main`, processor | With the fix |
| --- | ---: | ---: |
| `sintel-cave-dark.mkv` | 5.5 s | 5.4 s |
| `tears-of-steel-street-pan.mov` | 12.7 s | 12.6 s |
| `tears-of-steel-credits-crawl.mov` | 21.5 s | 21.4 s |
| `tears-of-steel-dark-interior.mov` | 5.6 s | 5.6 s |

### Red flicker without the needless proof

Where red flickers over a large part of the picture, the parallel pass took much longer than the single
one ([issue 1071](https://github.com/martinfrancois/seizurecheck/issues/1071)). One cause was the quick
proof of the red check. At 1920 by 1080 it took 0.3 to 1.4 s of processor time for a frame, and the exact
measurement that it is meant to spare 0.03 to 0.13 s. On such flicker the proof clears nothing, and the
exact measurement follows anyway. The proof is now left out where it reads at least a quarter as many
frames as the exact measurement
([ADR 0609](adr/0609-the-red-check-leaves-out-a-proof-that-can-spare-little.md)).

The clips below have 1920 by 1080 pixels. Those named film are 720 frames of *Tears of Steel* at 24 frames
per second, scaled up, from second 60 on, unless the line says otherwise. The others are drawn, at 30
frames per second. All six rule sets, JSON and HTML report, on hosted runners. Processor time is user and
system time together. The programs ran in turn on the same runner, two rounds each with 4 threads and
three with 24, and the times are means. The lines on the upper 24% and on no red flicker have two rounds
with 24 threads as well. The runners differ in speed, so only the times before and after in one cell
compare. They have 4 processors, so 24 threads share those: the elapsed time there is not that of a machine
with 24. The instructions were counted with 24 threads by Cachegrind, which runs one thread at a time.
Before is [state 4](#states-of-the-code-between-070-and-100). Figures of 2026-12-26:

| Clip | 4 threads, 14 GB: processor time | Elapsed time | 24 threads, 40 GB: processor time | Elapsed time | Instructions |
| --- | ---: | ---: | ---: | ---: | ---: |
| black and red in turn, 45 frames | 144.5 to 107.8 s (-25%) | 40.3 to 31.1 s (-23%) | 90.4 to 65.7 s (-27%) | 24.9 to 18.5 s (-26%) | 1077 to 766 billion (-29%) |
| the upper 26% grey and red in turn, 90 frames | 158.1 to 77.5 s (-51%) | 46.9 to 26.2 s (-44%) | 100.1 to 50.9 s (-49%) | 27.2 to 14.7 s (-46%) | 1060 to 480 billion (-55%) |
| two frames grey, two red, 90 frames | 222.0 to 151.7 s (-32%) | 60.3 to 42.2 s (-30%) | 137.8 to 91.3 s (-34%) | 37.2 to 25.3 s (-32%) | 1457 to 909 billion (-38%) |
| the upper 24% grey and red in turn, 90 frames | 14.4 to 14.5 s (+1%) | 4.5 to 4.6 s (+2%) | 15.5 to 15.6 s (0%) | 4.6 to 4.8 s (+4%) | not counted |
| film, no red flicker | 72.8 to 73.0 s (0%) | 20.2 to 20.7 s (+3%) | 77.1 to 77.3 s (0%) | 20.5 to 20.6 s (0%) | not counted |
| film, red flicker in the first second | 201.3 to 100.1 s (-50%) | 54.1 to 28.8 s (-47%) | 95.2 to 66.2 s (-30%) | 26.1 to 18.7 s (-28%) | 799 to 473 billion (-41%) |
| film, red flicker after 5 seconds | 149.6 to 116.2 s (-22%) | 41.0 to 32.7 s (-20%) | 108.0 to 89.4 s (-17%) | 29.3 to 24.5 s (-16%) | 890 to 680 billion (-24%) |
| film, red flicker in the last second | 157.5 to 157.4 s (0%) | 43.7 to 43.8 s (0%) | 113.3 to 113.6 s (0%) | 31.0 to 31.1 s (0%) | not counted |

The two lines without strong red flicker never reach the proof, and the change costs them nothing. With
the flicker in the last second the proof stays, because it reads 40 frames and the exact measurement 720.
[Issue 1104](https://github.com/martinfrancois/seizurecheck/issues/1104) is about that case.

The drawn clips still take longer in the parallel pass than in the single one, `--memory 3300MB`. That one
took 46.9, 31.6 and 59.6 s of processor time on the first three clips, so the parallel pass with 4 threads
still needs 2.3 to 2.5 times as much. Another run compared 45 frames of black and red in turn at two frame
rates, with three rounds on 4 and on 24 threads. At 24 frames per second the parallel pass needs 0.81 to
0.82 times as much as the single one, down from 1.6 to 1.8 times. At 30 it needs 2.1 times as much, down from
2.8 to 2.9 times.
[Issue 1084](https://github.com/martinfrancois/seizurecheck/issues/1084) and
[issue 1106](https://github.com/martinfrancois/seizurecheck/issues/1106) are about the rest at 30.

**Where the proof would have cleared the red**, leaving it out can cost time. In the next clips the upper
40% of the picture switch every two frames between saturated red and a pink close to it in colour. The cheap
checks can't clear that, and the proof can. It cleared all of it, apart from the red flicker in the third
clip:

| Clip | 4 threads, 14 GB: processor time | Elapsed time | 24 threads, 40 GB: processor time | Elapsed time | Instructions |
| --- | ---: | ---: | ---: | ---: | ---: |
| film, in the first second | 65.5 to 65.7 s (0%) | 18.6 to 18.6 s (0%) | 72.8 to 74.9 s (+3%) | 19.9 to 20.5 s (+3%) | not counted |
| film, for a second after 5 seconds | 71.6 to 73.5 s (+3%) | 20.0 to 20.3 s (+2%) | 80.1 to 85.1 s (+6%) | 21.6 to 22.9 s (+6%) | 398 to 432 billion (+9%) |
| film, red flicker in the first second and this for 2 seconds after 15 seconds | 129.9 to 89.8 s (-31%) | 35.0 to 25.0 s (-28%) | 132.0 to 92.5 s (-30%) | 35.7 to 25.4 s (-29%) | 828 to 523 billion (-37%) |
| film, in the last 2 seconds | 73.5 to 73.6 s (0%) | 20.2 to 20.2 s (0%) | 80.5 to 80.8 s (0%) | 21.8 to 21.9 s (0%) | not counted |
| film, all through 120 frames | 30.1 to 25.5 s (-15%) | 8.8 to 7.4 s (-16%) | 25.7 to 28.9 s (+12%) | 7.3 to 8.2 s (+11%) | 137 to 164 billion (+20%) |

The largest loss is 12% of the time and 20% of the instructions, with 24 threads and this red in every
frame. With 4 threads the same clip gains 15%. Strong red flicker, which the proof can't clear, gains 17 to
49% with 24 threads and 22 to 51% with 4, unless it comes near the end.

With 4 threads and 5 GB, where the small parallel pass runs, the processor time of every clip in both
tables changed by the same amount as with 14 GB, within two percentage points.

The largest amount of memory in use didn't grow on the clips of the first table beyond the spread of the
rounds. In the second table it grew by 2.2 to 2.4%, or 47 to 76 MiB, with 24 threads on the first, second and
last clip. The exact measurement keeps at least 28 bytes for each pixel, 55 MiB here, and on these clips it
didn't run before. Those are means of the five rounds on two runners. With 4 threads and 14 GB the use jumps
by about 120 MiB from round to round, also in the program before the change. Six more rounds on the first clip
gave a mean of 2369 MiB before and 2377 MiB after.

*Tears of Steel* at 1280 by 720 and 38 more public clips and pictures gave the same JSON and HTML reports
before and after, on 4 and on 24 threads. Where a clip takes 5 s or more, its processor time differed by
at most 3%, in both directions. None of them reaches the quick proof.

### At 120 frames per second

[Issue 587](https://github.com/martinfrancois/seizurecheck/issues/587) asked what an analysis at
120 frames per second costs. The input is 240 frames, 2 seconds, of black and saturated red frames
in turn, the video that sets every stage to work, written with FFmpeg 8.1.3 as FFV1 in Matroska with
BT.709 colours:

```sh
for size in 1920x1080 3840x2160; do
  ffmpeg -f lavfi -i "color=c=black:s=$size:r=60:d=2" -f lavfi -i "color=c=red:s=$size:r=60:d=2" \
    -filter_complex "[1]setpts=PTS+1/(120*TB)[b];[0][b]interleave,setpts=N/(120*TB),fps=120" \
    -frames:v 240 -c:v ffv1 -pix_fmt yuv420p -color_primaries bt709 -color_trc bt709 \
    -colorspace bt709 -color_range tv "red-flashes-$size-120.mkv"
done
```

A release build of the change of issue 587 ran on the machine above, kept to four processors:

```sh
taskset -c 0-3 seizurecheck red-flashes-3840x2160-120.mkv --threads 4 --json report.json \
  --rule-set wcag-2-3-1
```

The peak is the process's peak resident set in MiB, the time the wall-clock time of the whole
command, the faster of two runs, with a load average of 3 to 11 on the machine. The estimates are
the command's two estimates of
[ADR 0337](adr/0337-the-command-refuses-an-analysis-that-needs-more-memory-than-is-available.md),
for typical video and for video that flashes over the whole frame, in GB. Every rule
set fails every run. Figures of 2026-12-20, before
[ADR 0572](adr/0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md) and
[ADR 0534](adr/0534-the-estimate-for-flashing-video-has-a-frame-rate-term-of-its-own.md) raised
some of the estimates. At 120 frames per second each estimate added 240 bytes per pixel then, 4 for
each frame per second above 60:

| Rule sets | 1920 by 1080, peak | Estimates | Time | 3840 by 2160, peak | Estimates | Time |
| --- | --- | --- | --- | --- | --- | --- |
| WCAG 2.3.1 | 784 | 1.0, 1.2 | 4.9 s | 3,084 | 3.4, 4.1 | 22.2 s |
| Trace proposal | 716 | 0.8, 1.0 | 2.8 s | 2,810 | 2.7, 3.6 | 11.8 s |
| ISO 9241-391 | 1,305 | 1.3, 1.7 | 10.4 s | 2,962 | 4.6, 6.3 | 41.0 s |
| ITU-R BT.1702-3 | 1,239 | 1.3, 1.6 | 5.8 s | 2,669 | 4.6, 5.7 | 22.9 s |
| Ofcom | 1,365 | 1.4, 1.8 | 10.6 s | 3,200 | 4.8, 6.6 | 42.0 s |
| NHK/JBA | 1,363 | 1.4, 1.7 | 7.6 s | 3,168 | 5.1, 6.3 | 30.9 s |
| WCAG 2.3.1 and the Trace proposal | | | | 2,302 | 3.5, 5.0 | 31.3 s |
| all six | 2,697 | 2.7, 3.6 | 20.5 s | 8,830 | 10.1, 13.9 | 151.8 s |

At 1920 by 1080 every peak stays under the second estimate. Those of the four broadcast rule sets
and of all six lie between the two. At 3840 by 2160 every peak stays under the first estimate except the Trace proposal's,
which lies between the two. All six at 3840 by 2160 ran once, and its peak of 8.6 GiB is above
what a machine of 8 GB has. The time is 2 seconds of video, so the analysis took 1.4 to 10 times
as long as the video at 1920 by 1080 and 6 to 76 times at 3840 by 2160.

### The code values of 8-bit video in 8 bits

[ADR 0323](adr/0323-the-code-values-of-8-bit-video-are-kept-in-8-bits.md) keeps the R'G'B' code
values of 8-bit video in a byte per component: 3 bytes per pixel less for each frame the analysis
keeps, 9 for the three frames it keeps at 30 frames per second. Release builds of `main` at
9ceed5bd and of the change, each run in the `seizurecheck-perf-profile` container behind
`taskset -c 8-11`, in turn, three rounds, on 2026-12-01. The load average was 7.2 at the start and
1.5 at the end. Instructions in user mode are the fewest of the three rounds, the processor time
(task clock) the least, and the peak resident set of the process the highest. The JSON reports of
the command were the same bytes on both builds.

| Run | Instructions, `main` | Change | Processor time, `main` | Change | Peak, `main` | Change |
| --- | --- | --- | --- | --- | --- | --- |
| `seizurecheck`, all six, 4 threads, fast cuts clip, 1920 by 1080, 8-bit, 30 fps | 1,887.0 billion | +0.57% | 125.2 s | -0.3% | 1,259.4 MiB | -18.0 MiB |
| `seizurecheck`, all six, 4 threads, forest clip, first 2 s, 3840 by 2160, 8-bit, 60 fps | 4,044.8 billion | +0.53% | 299.5 s | -0.1% | 5,018.6 MiB | -120.1 MiB |
| `seizurecheck`, all six, 4 threads, red flashes, 1920 by 1080, 8-bit | 2,367.4 billion | +0.83% | 104.4 s | +0.1% | 1,087.3 MiB | +0.3 MiB |
| `analysis_speed`, all six, 1 thread, sRGB, flashing, 60 frames | 424.8 billion | +0.59% | 17.0 s | +1.0% | 792.8 MiB | -17.7 MiB |
| `analysis_speed`, all six, 1 thread, sRGB, noise, 60 frames | 823.9 billion | +0.83% | 70.2 s | +0.4% | 955.1 MiB | -17.9 MiB |
| `analysis_speed`, all six, 1 thread, SDR video, pan, 60 frames | 642.8 billion | +0.34% | 35.7 s | +0.8% | 1,011.4 MiB | -17.5 MiB |
| `analysis_speed`, all six, 1 thread, PQ 10 bit, flashing red, 60 frames | 665.3 billion | -0.08% | 25.7 s | +0.8% | 996.4 MiB | +1.5 MiB |

The 8-bit runs at 1920 by 1080 held 17.5 to 18.0 MiB less: the 9 bytes per pixel are 17.8 MiB.
The forest clip at 60 frames per second keeps five frames and held 120.1 MiB less. The peak of the
red flashes moved between 1,063.7 and 1,087.6 MiB over the runs of one build, so the 18 MiB do not
show there. PQ 10 bit keeps 16 bits; its peak was 996.4 MiB in each run of `main` and 997.5 to
997.9 MiB with the change, 1.5 MiB more that the change does not explain.

On flashing sRGB and on PQ 10 bit every run of the change took longer than every run of `main`:
16.98 to 17.04 s against 17.15 to 17.26 s, and 25.70 to 25.74 s against 25.90 to 25.98 s. Those
two moved by less than 0.7% between rounds of one build, so their +1.0% and +0.8% are a slowdown.
On the pan, the noise and the three command runs the times of the two builds overlapped.

`analysis_speed "all six" --size 2160p --frames 20 --repeat 2`, three rounds of each build, time
per frame and the highest peak at 3840 by 2160. The load at the start of a run was below 3 in the
first and third rounds and between 8 and 15 in the second:

| Run | `main` | Change |
| --- | --- | --- |
| sRGB, flashing | 1,102.5, 1,107.5, 1,113.2 ms; 3,021.6 MiB | 1,113.5, 1,113.8, 1,114.4 ms; 2,950.6 MiB |
| SDR video, pan | 2,456.1, 2,520.0, 2,475.2 ms; 3,730.2 MiB | 2,733.8, 2,549.3, 2,540.1 ms; 3,659.0 MiB |

The fastest runs of the change were 1.0% and 3.4% slower; the runs of `main` on the pan spread by
2.6%. The peaks were 71.0 and 71.2 MiB lower, the 9 bytes per pixel.

An earlier comparison against `main` at c42af22c, before the base moved, ran the same cases in two
and three rounds with other work on the machine. Its differences in instructions were these within 0.1
percentage point, and it showed no time difference: at 3840 by 2160 the fastest runs differed by -0.7% on flashing sRGB
and +0.5% on the pan.

Two versions before this one were dropped. The first narrowed with a check that panics on a value
above a byte, and kept the steps of WCAG's gradual red as they were: on flashing sRGB frames it
counted 2.7% more instructions, and 1.06% more on PQ 10 bit, which keeps 16 bits. A profile by
instructions on PQ 10 bit showed why: with two widths of code values, the loop over the pixels
calls the two steps of each gradual red reading from two places, and the compiler stopped inlining
them. `#[inline]` changed nothing; `#[inline(always)]` took PQ 10 bit back to `main` (-0.08%) and
flashing sRGB to +1.13%. The second narrowed each packed pixel through `[u16; 3]`, 21 instructions
per pixel in that loop; narrowing the samples in one flat loop took flashing sRGB to +0.59%.

The commands, from the repository's root, with `SEIZURECHECK_FOOTAGE` naming the folder of the real
footage that `cargo xtask real-footage` fetches. The red flashes were an APNG made for the
measurement and kept outside the repository, so they are left out. The build copies the binaries
out of the build volume. Each run goes through `perf stat` in the profile container, keeps the
JSON report in `target/perfbin/out` and prints the peak resident set of the command in KiB:

```sh
ci/run cargo build --locked --release -p seizurecheck-cli -p seizurecheck-core --example analysis_speed --bins
ci/run sh -c 'mkdir -p /work/target/perfbin/out && cp /var/cache/seizurecheck/target/release/seizurecheck /var/cache/seizurecheck/target/release/examples/analysis_speed /work/target/perfbin/'
p() { podman run --rm --security-opt seccomp=unconfined --security-opt label=disable \
  -v "$PWD/target/perfbin:/b" -v "$SEIZURECHECK_FOOTAGE:/footage:ro" localhost/seizurecheck-perf-profile \
  python3 -c 'import resource, subprocess, sys; subprocess.run(sys.argv[1:]); print(resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss, "KiB")' \
  taskset -c 8-11 perf stat -e cpu_atom/instructions/u,task-clock -- "$@"; }
p /b/seizurecheck --threads 4 --json /b/out/fast-cuts.json /footage/big-buck-bunny-fast-cuts-1080p30.mp4
p /b/seizurecheck --threads 4 --to 2 --json /b/out/forest.json /footage/big-buck-bunny-forest-2160p60.mp4
p /b/analysis_speed "all six" --content sRGB --picture flashing --frames 60
p /b/analysis_speed "all six" --content sRGB --picture noise --frames 60
p /b/analysis_speed "all six" --content "SDR video" --picture pan --frames 60
p /b/analysis_speed "all six" --content "PQ 10 bit" --picture "flashing red" --frames 60
p /b/analysis_speed "all six" --content sRGB --picture flashing --size 2160p --frames 20 --repeat 2
p /b/analysis_speed "all six" --content "SDR video" --picture pan --size 2160p --frames 20 --repeat 2
```

### The frame map one direction at a time

[ADR 0326](adr/0326-the-frame-map-is-built-one-direction-at-a-time.md) builds the frame map of the
pattern detectors one direction at a time: the chains of one direction, 6 bytes per pixel, and 4
bytes per pixel of what each pixel keeps of the others, in place of the chains of four
directions, 24 bytes per pixel. That is 14 bytes per pixel less, once for all detectors: 27.7 MiB
at 1920 by 1080 and 110.7 MiB at 3840 by 2160. Release builds of `main` at 9ceed5bd and of the
change, each run in the `seizurecheck-perf-profile` container behind `taskset -c 12-15`, on
2026-12-02, with other work on the machine: the load average was between 11 and 36. The commits
on `main` after 9ceed5bd up to 57733315 change the decoder and documents only.

Two rounds of each build, one after the other per case. Instructions in user mode are the fewest
of the rounds and the peak resident set of the process the highest. The JSON reports of the
`seizurecheck` runs were the same bytes on both builds; `analysis_speed` writes none.

| Run | Instructions, `main` | Change | Peak, `main` | Change |
| --- | --- | --- | --- | --- |
| `seizurecheck`, all six, 4 threads, red flashes, 1920 by 1080, 8-bit | 2,367.6 billion | -2.59% | 1,087.5 MiB | -26.2 MiB |
| `seizurecheck`, all six, 4 threads, stripes with a period of 8 pixels, 1920 by 1080, 8-bit | 1,607.5 billion | -8.33% | 619.0 MiB | -26.3 MiB |
| `seizurecheck`, all six, 4 threads, fast cuts clip, 1920 by 1080, 8-bit, 30 fps | 1,887.3 billion | -4.23% | 1,258.6 MiB | -26.2 MiB |
| `seizurecheck`, all six, 4 threads, forest clip, first 2 s, 3840 by 2160, 8-bit, 60 fps | 4,044.9 billion | -3.29% | 5,016.8 MiB | -109.8 MiB |
| `analysis_speed`, all six, 1 thread, sRGB, flashing, 60 frames | 424.8 billion | -4.14% | 792.7 MiB | -27.6 MiB |
| `analysis_speed`, all six, 1 thread, PQ 10 bit, flashing red, 60 frames | 665.3 billion | -2.66% | 996.4 MiB | -27.5 MiB |
| `analysis_speed`, all six, 1 thread, SDR video, pan, 60 frames | 642.8 billion | -3.46% | 1,011.4 MiB | -28.0 MiB |

The processor time of these runs moved with the load by up to 30% between rounds of one build,
so it shows nothing at 1%. The cycles in user mode move less with the load. These runs alternate
the two builds, run after run, and give the fewest and the median cycles of each:

| Run | Alternations | Cycles, `main`, fewest | Change | Median, `main` | Change |
| --- | --- | --- | --- | --- | --- |
| `pattern_speed`, 1 thread, binary noise per pixel, 30 frames | 6 | 44.79 billion | -0.6% | 45.48 billion | -1.0% |
| `pattern_speed`, 1 thread, stripes with a period of 20 pixels, 30 frames | 6 | 24.35 billion | -2.1% | 25.31 billion | -2.9% |
| `analysis_speed`, all six, 1 thread, sRGB, flashing, 30 frames | 10 | 41.37 billion | +0.1% | 42.28 billion | +0.3% |
| `analysis_speed`, all six, 1 thread, sRGB, noise, 20 frames | 6 | 106.98 billion | -2.8% | 107.12 billion | -1.9% |
| `analysis_speed`, all six, 1 thread, SDR video, pan, 20 frames | 6 | 56.55 billion | -0.1% | 57.18 billion | -0.7% |
| `analysis_speed`, all six, 1 thread, sRGB, flashing, 3840 by 2160, 6 frames | 5 | 38.03 billion | -0.9% | 38.64 billion | -0.7% |
| `pattern_speed`, 4 threads, binary noise per pixel, 30 frames | 6 | 48.22 billion | +0.3% | 48.61 billion | +0.5% |
| `analysis_speed`, all six, 4 threads, sRGB, flashing, 30 frames | 6 | 50.06 billion | +1.1% | 50.48 billion | +0.8% |

On four threads the map passes over the bands four times where it passed once, and the threads
meet after each pass. Over the six alternations on flashing sRGB, at a load average of 20 to 25,
the change took 1.3% more cycles in all and 0.5% more wall time, 32.33 s against 32.18 s. The
wall time of the noise, at 15 to 20, was 3.6% more at the fewest and 1.1% less at the median;
runs of 4 to 6 seconds move that much with the load. A first set of six alternations on flashing
sRGB with one thread gave +1.9% at the fewest and +0.6% at the median, because one run of `main`
was 4.4% below its other runs; the ten alternations above replace it.

Against `main` at 45f1b4dd, which keeps the code values of 8-bit video in 8 bits, the change
rebased onto it was measured again in the same way, the first three rows before the corrections
of the review and the last four after them. In the fourth row `main`, the change before the
corrections and the change after them ran in turn; the row compares the last with `main`. The
wall time is that of the run in the container:

| Run | Alternations | Load average | Cycles, fewest | Median | Wall time, fewest | Median |
| --- | --- | --- | --- | --- | --- | --- |
| `analysis_speed`, all six, 1 thread, sRGB, flashing, 30 frames | 8 | 27 to 34 | +0.2% | -0.5% | -1.3% | +0.9% |
| `pattern_speed`, 1 thread, binary noise per pixel, 30 frames | 6 | 22 to 35 | 0.0% | +0.3% | -0.3% | +0.2% |
| `analysis_speed`, all six, 4 threads, sRGB, flashing, 30 frames | 6 | 27 to 29 | +3.0% | +1.6% | +1.3% | +1.3% |
| `analysis_speed`, all six, 4 threads, sRGB, flashing, 30 frames, both versions of the change in turn | 6 | 18 to 24 | +3.4% | +2.4% | -0.8% | +1.2% |
| `analysis_speed`, all six, 4 threads, sRGB, flashing, 30 frames | 8 | 6 to 9 | +0.6% | 0.0% | -0.5% | +0.2% |
| `seizurecheck`, all six, 4 threads, stripes with a period of 8 pixels | 4 | 12 to 14 | -5.3% | -5.7% | -3.3% | +7.6% |
| `seizurecheck`, all six, 4 threads, fast cuts clip | 3 | 9 to 12 | +1.6% | +2.6% | +2.6% | +2.8% |

On the stripes the change took less wall time than the run of `main` beside it in three of four
pairs, 28.7 to 37.0 s against 30.4 to 37.6 s, and its third run took 43.1 s against 29.7 s. On
the fast cuts every run of the change took longer than the run of `main` beside it, by 1.0% to
2.8%: more than the 1% that
[ADR 0323](adr/0323-the-code-values-of-8-bit-video-are-kept-in-8-bits.md) allows.
On 2026-12-07 martinfrancois accepted that cost for this change alone
([ADR 0359](adr/0359-the-frame-map-built-one-direction-at-a-time-may-take-2-6-percent-more-time.md)).
A profile of the cycles of one run of each puts the loop that read the four planes at 6.6% of all cycles on
`main` and the four loops of the change at 8.4%. Each pass reads the chains of its direction, 6
bytes per pixel, and, at a pixel with a chain, the map pixel and what the pixel keeps, 10 bytes,
where `main` read the four planes once. Why that costs more on the clip than on the generated
pictures was not measured. The JSON reports of the stripes and the fast cuts were the same bytes,
and the peaks 27.5 to 33.0 MiB lower.

Measured again on 2026-12-08 after a rebase onto `main` at 54c43724, behind `taskset -c 16-23` with
no other heavy work on the machine, four alternations of the fast cuts clip on four threads took
2.3% more wall time at the fewest and 2.4% at the median, and 2.5% more cycles at the median.
Beside other heavy work on the same processors the same runs came to 3.6% more cycles.
[ADR 0359](adr/0359-the-frame-map-built-one-direction-at-a-time-may-take-2-6-percent-more-time.md)
has these figures.

The red flashes and the stripes were animated PNG files made for the measurement and kept outside
the repository, 60 frames of 8-bit sRGB at 30 frames per second.

Three versions before this one were dropped, each measured against the same `main`:

* The first read every pixel in every direction and cleared and counted the map in passes of
  their own: 11% more instructions on the red flashes, 10.6% more on the stripes and 24% more on
  the fast cuts.
* The second skipped the pixels without a chain in a direction, and in the last direction read
  the period down and to the right of the pixels beside it from what they keep, in place of a
  plane of its own. In eight alternations it took 7.8% more cycles on binary noise, 3.3% more on
  stripes with a period of 20 pixels and 2.0% more on flashing sRGB, the fewest of each, with
  3.15% more instructions on the noise.
* The third cleared each pixel in the first direction and counted it in the last, two passes
  fewer: 5.9% more cycles on the noise, 0.2% more on the stripes and the flashing, in six
  alternations.

The loop over the pixels called one function for every direction, which matched the direction
at every pixel. Compiled once per direction, with the sample passed in, it took 2.5% fewer
instructions and 0.6% fewer cycles than `main` on the noise, at the fewest. That is the version
kept, in the tables above.

The commands, from the repository's root, with `SEIZURECHECK_FOOTAGE` naming the folder of the real
footage that `cargo xtask real-footage` fetches. The build copies the binaries out of the build
volume. `p` runs a command through `perf stat` and prints the peak resident set in KiB; `c`
counts the cycles of the alternated runs:

```sh
ci/run cargo build --locked --release -p seizurecheck-cli -p seizurecheck-core --example analysis_speed --example pattern_speed --bins
ci/run sh -c 'mkdir -p /work/target/perfbin/out && cp /var/cache/seizurecheck/target/release/seizurecheck /var/cache/seizurecheck/target/release/examples/analysis_speed /var/cache/seizurecheck/target/release/examples/pattern_speed /work/target/perfbin/'
p() { podman run --rm --security-opt seccomp=unconfined --security-opt label=disable \
  -v "$PWD/target/perfbin:/b" -v "$SEIZURECHECK_FOOTAGE:/footage:ro" localhost/seizurecheck-perf-profile \
  python3 -c 'import resource, subprocess, sys; subprocess.run(sys.argv[1:]); print(resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss, "KiB")' \
  taskset -c 12-15 perf stat -e cpu_atom/instructions/u,task-clock -- "$@"; }
c() { podman run --rm --security-opt seccomp=unconfined --security-opt label=disable \
  -v "$PWD/target/perfbin:/b" -v "$SEIZURECHECK_FOOTAGE:/footage:ro" localhost/seizurecheck-perf-profile \
  taskset -c 12-15 perf stat -e cpu_atom/instructions/u,cpu_atom/cycles/u -- "$@"; }
p /b/seizurecheck --threads 4 --no-html --json /b/out/fast-cuts.json /footage/big-buck-bunny-fast-cuts-1080p30.mp4
p /b/seizurecheck --threads 4 --no-html --to 2 --json /b/out/forest.json /footage/big-buck-bunny-forest-2160p60.mp4
p /b/analysis_speed "all six" --content sRGB --picture flashing --frames 60
p /b/analysis_speed "all six" --content "PQ 10 bit" --picture "flashing red" --frames 60
p /b/analysis_speed "all six" --content "SDR video" --picture pan --frames 60
c /b/pattern_speed --picture "binary noise per pixel" --frames 30
c /b/pattern_speed --picture "stripes, period 20 pixels" --frames 30
c /b/analysis_speed "all six" --content sRGB --picture flashing --frames 30
c /b/analysis_speed "all six" --content sRGB --picture noise --frames 20
c /b/analysis_speed "all six" --content "SDR video" --picture pan --frames 20
c /b/analysis_speed "all six" --content sRGB --picture flashing --size 2160p --frames 6
c /b/pattern_speed --threads 4 --picture "binary noise per pixel" --frames 30
c /b/analysis_speed "all six" --threads 4 --content sRGB --picture flashing --frames 30
c /b/seizurecheck --threads 4 --no-html --json /b/out/fast-cuts.json /footage/big-buck-bunny-fast-cuts-1080p30.mp4
```

### 7680 by 4320 pixels

[Issue 586](https://github.com/martinfrancois/seizurecheck/issues/586) asked what an analysis of
8K video costs. The clip is 60 frames, 2 seconds at 30 frames per second, of 7680 by 4320
pixels: a square of 1920 by 1920 that turns white and black every frame, a second one that turns
saturated red and black, and still upright stripes of 16 white and 16 black pixels across the
lower third. FFmpeg 8.1.4 with libx265 in the Alpine image of
`crates/seizurecheck-decode/tests/fixtures/generate.sh` wrote it as HEVC at level 6 in MP4, and
once lossless, with `params` set to `level-idc=6` and to `lossless=1`:

```sh
ffmpeg -filter_complex "color=c=black:s=7680x4320:r=30:d=2[background];
  color=c=black:s=7680x1456:r=30:d=2,drawgrid=w=32:h=10000:t=16:c=white,crop=7680:1440:0:16[stripes];
  [background][stripes]overlay=0:2880,
  drawbox=x=1920:y=720:w=1920:h=1920:c=white:t=fill:enable='eq(mod(n,2),0)',
  drawbox=x=4800:y=720:w=1920:h=1920:c=red:t=fill:enable='eq(mod(n,2),0)',
  format=yuv420p,setparams=range=tv:color_primaries=bt709:color_trc=bt709:colorspace=bt709" \
  -frames:v 60 -c:v libx265 -preset ultrafast \
  -x265-params "$params:pools=2:frame-threads=1:rc-lookahead=5:bframes=0:lookahead-slices=0" \
  -tag:v hvc1 -color_primaries bt709 -color_trc bt709 -colorspace bt709 -color_range tv \
  eight-k-hevc-level-6.mp4
```

A release build of the change of issue 586 ran on the machine above, kept to four processors:

```sh
taskset -c 0-3 seizurecheck eight-k-hevc-level-6.mp4 --threads 4 --json report.json \
  --rule-set trace
```

The peak is the process's peak resident set in MiB, the time the wall-clock time of the whole
command, the faster of two runs. The estimates are the command's two estimates of
[ADR 0337](adr/0337-the-command-refuses-an-analysis-that-needs-more-memory-than-is-available.md),
for typical video and for video that flashes over the whole frame, in GB. Both rule sets fail
both clips. Figures of 2026-12-20, before
[ADR 0572](adr/0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md) raised
some of the estimates:

| Clip | Rule sets | Peak | Estimates | Time, 4 threads | Peak, 1 thread | Time, 1 thread |
| --- | --- | --- | --- | --- | --- | --- |
| HEVC, level 6 | Trace proposal | 4,087 | 2.0, 5.7 | 5.1 s | 4,067 | 12.2 s |
| HEVC, level 6 | WCAG 2.3.1 | 5,129 | 5.2, 7.7 | 6.5 s | 5,122 | 16.3 s |
| HEVC, lossless | Trace proposal | 4,098 | 2.0, 5.7 | 5.5 s | | |
| HEVC, lossless | WCAG 2.3.1 | 5,102 | 5.2, 7.7 | 6.7 s | | |
| animated PNG of `eight_k.rs`, 10 frames | Trace proposal | 4,316 | 2.0, 5.7 | 30.4 s | 5,633 | 34.8 s |

Every peak lies between the two estimates, except the animated PNG's on one thread, which is
0.3 GB above the second.
[ADR 0573](adr/0573-the-frames-decoded-ahead-are-limited-in-bytes.md) then limited the frames decoded
ahead in bytes. On 2026-12-24 the same pictures in an animated PNG written by FFmpeg peaked at
4,498 MiB on one thread and 4,312 MiB on four, and an HEVC clip like the first at 3,796 and
3,810 MiB, all below the second estimate. The animated PNG is analysed as a loop, its 10 frames and 5
seconds more, 160 frames in all against the HEVC clip's 60
([ADR 0078](adr/0078-animated-images-are-analysed-as-loops.md)).

[ADR 0576](adr/0576-an-estimate-falls-when-a-change-removes-the-memory-it-was-measured-for.md)
measured both again on 2026-12-25: at most 4,782 and 4,492 MiB on one, four and 24 threads.

The other rule sets were not run at this size. Since ADR 0576 their
estimates for typical video, with a report, are 10.8 GB for ITU-R BT.1702-3, 12.8 GB for ISO
9241-391, 11.7 GB for Ofcom, 12.5 GB for NHK/JBA and 37.9 GB for all six. Under all
six, the command ended without a verdict on the HEVC clip on this machine on 2026-12-20, before the
analysis, with the estimate of that day: "needs about 31.7 GB of memory under the selected rule
sets, and 28.4 GB are available".

### The lit area of the frame

The warning for a possible flash on a moving object
([ADR 0463](adr/0463-a-moving-flash-is-warned-of-from-the-lit-area-of-the-frame.md)) reads 2,170
pixels of a 1920 by 1080 frame and follows how often each of them turns. The table gives the median
time of the stage per frame inside `film_speed`, on 240 frames and 4 threads, measured on 2026-12-23
on the computer of the tables above while other programs ran. The stage was timed in a separate
build, because the difference between two whole runs was smaller than the noise.

| Rule sets | Reading the samples | Following their turns | Share of a frame's time |
| --- | ---: | ---: | ---: |
| all six | 0.03 ms | 0.02 ms | 0.4% |
| Ofcom | 0.05 ms | 0.01 ms | 0.6% |

Two changes to the first version made it this cheap. It read 18,711 samples. Each sample stands for a
cell of the grid, only cells that an edge crosses can be wrong, and an eighth as many give the same
warnings on all test videos and all real footage. It also converted each sample before it read the
next one. Reading all code values first and converting them after that takes a third of the time,
because the reads wait for memory together.

The stage keeps 45 bytes per sample and critical difference, which is less than 0.5 MB at 1920 by 1080
under all six rule sets.

### Flashes that move

The count over the whole frame ([ADR 0465](adr/0465-a-flash-that-moves-is-counted-over-the-whole-frame.md)) adds up the
transitions of each frame in cells and links them. `film_speed` on 240 frames with 4 threads, measured on 2026-12-23
against `5a8a0aba`. Each figure is the mean of 8 runs per revision in the order base, head, head, base. Other
work kept the machine busy, so both columns are slower than on an idle one:

| Rule sets | Before | After | |
| --- | ---: | ---: | ---: |
| all six | 16.21 ms | 16.60 ms | +2.4% |
| Ofcom | 10.99 ms | 11.21 ms | +2.0% |

The first version took 7.5% more for all six. What made it cheap:

- The batch paths hold a frame's transitions as one bit a pixel, and one addition counts those of eight cells.
- A frame is read further only when enough pixels change one way to break an area limit.
- Rule sets that ask for the same area of the same transitions share the parts of a frame.
- The densest window is not searched for in a frame that brightens about as much as it darkens, such as a pan.

The two-hour film of the table above was not measured again.

Adding the transitions to the cells later got cheaper. A batch took the two rows of a tile one after the
other, with two divisions for each block of 64 pixels, and copied the strong transitions into two small
buffers first. Under all six rule sets, for luminance transitions in pictures whose width is a multiple of
64 and at most 2,048 pixels, it now adds both rows of a block at once and needs neither. Everything else
takes the general way as before.

Ten one-minute passages of *Dominion* (1080p) with all six rule sets, `--threads 8` and both reports, were
sampled every millisecond on 2026-12-27 on 8 reserved processors, one run of each build in turn. Samples in
`moving_count.rs` went from 26.9 s to 23.1 s of processor time, out of 1,405 s for the whole check before.
The last seconds of each passage, where frames are checked one at a time, are left out. The build after also
held three changes to other parts, which don't touch this file.

Following the luminance of the samples got cheaper too. Groups of 32 samples in which none can turn were
already skipped. In the other groups one comparison now finds the samples that changed too little since their
last turn, before the closer look at a sample. The times stand under
[the small buffers](#planes-and-small-buffers-that-are-used-again).

### The relaxed tier under all six

Under all six rule sets a batch looks back at how strong each run was before a later frame of the batch
wrote to its place, and it asks which pixels take part in a luminance flash and a red flash at once. Both
read more than they needed ([issue 1087](https://github.com/martinfrancois/seizurecheck/issues/1087)). The
look back went through the entries of the whole band for each block of 64 pixels; now the entries of a block
are chained. The question about both flashes looked up every pixel with a recent red change; now the counter
first says whether any pixel of the block has enough runs.

Four one-minute passages of *Dominion* (1080p) with all six rule sets, `--threads 24` and both reports,
sampled every millisecond on 2026-12-26 with the two builds in turn. Processor time over five runs each:

| Work | Before | After |
| --- | ---: | ---: |
| Looking back at the strong runs | 9.6 s | 1.1 s |
| Keeping what a later frame overwrites | 0.7 s | 0.9 s |
| Counting a tile, with the question about both flashes | 41.5 s | 38.2 s |

Other work kept the machine busy, so the seconds are not those of an idle one. The build after also held
the change to the highest count below, which has no part in these rows.

On 152 pictures from a passage with flashing, counting a tile went from 2,870 to 2,194 million
instructions. No look back happens in those pictures, so it has no count of its own.

When a change made a run strong that had started weak, the tier needed the frame of its start and searched
the ring of the counter back for it, frame by frame, through up to 63 frames. It now notes the start of
every run that starts weak, which takes 64 bytes for each block of 64 pixels, about 2 MB for each relaxed
tier at 1080p. It only searches where it doesn't know the start. Ten one-minute passages of *Dominion* with
all six rule sets, `--threads 8` and both reports, sampled every millisecond on 2026-12-27 on 8 reserved
processors, without the last seconds of each passage: the tier went from 28.0 s to 21.5 s of processor time,
out of 1,405 s for the whole check. The build after was not published. It held an earlier version of this
change, which still had a way of its own for tiles without a strong change, and three others that don't touch
the tier's code. Each passage ran once with each build, so the spread between runs isn't known.

### The cells of the flash maps from a table

A check that writes a report adds the runs that start in each block of 64 pixels to the cells of the
flash map ([ADR 0608](adr/0608-the-map-of-the-flashes-adds-up-the-runs-the-count-starts.md)). To find
these cells it divided three times for each part of a block that lies in another cell or row, so six
times for a block at 1080p, although every band of the picture is cut into blocks in the same way. The
cells now come from a table that each map works out once for the whole check.

Nine one-minute passages of *Dominion* (1080p) with all six rule sets, `--threads 8` and both reports, sampled every
millisecond on 2026-12-27 on 8 reserved processors, one run of each build in turn. The builds are
[state 5](#states-of-the-code-between-070-and-100) and this change on top of it. Processor time, without the last
seconds of each passage, where frames are checked one at a time:

| Work | Before | After |
| --- | ---: | ---: |
| Adding the started runs to the cells | 21.9 s | 11.6 s |
| The rest of the maps | 1.3 s | 1.4 s |
| The whole check | 1,262.3 s | 1,254.2 s |

The function takes 47% less time, which is 0.8% of the whole check. The last row comes from single
runs, so it can't show a gain of that size on its own. The parts that this change does not touch, such
as the highest count, the relaxed tier and the moving flashes, stayed within 0.3 s each.

On hosted runners with 4 threads, six runs of each build, the function took 45% less in total on six
public clips that go through the batched pass over all six rule sets together, as the film does (30% to
63% by clip). On one clip that doesn't, because it has the primaries of 625-line BT.601, it took 41%
less.

The figures are of a build that worked the table out once for each batch, for all of its maps, and again
for each frame that was checked on its own. Now each map has a table of its own, which has no figure
here, and neither have frames checked one at a time.

An earlier trial of such a table was rejected because it saved no instructions and whole runs showed no
gain. The likely reason: a division counts as one instruction but takes many cycles, so a count of
instructions hides this gain, and whole runs spread by more than 1%.

### The highest count of a failure

[ADR 0532](adr/0532-a-failure-reports-its-highest-count.md) has a counter write down the starts of runs
that its rings have no place for. In 0.6.0 this took about 1.4 times the instructions where most of the
frame flashes. Most of it was one step: when a counter gives up its packed form, it looked up the frame
of each such start in an ordered map, pixel by pixel. It now gathers the starts of 64 pixels first and
looks up each frame once for them ([issue 990](https://github.com/martinfrancois/seizurecheck/issues/990)).
The strengths of the relaxed tier now also look up the newest runs of 64 pixels at once.

Instructions of `analysis_speed` with all six rule sets, 1 thread and 30 frames, counted with Valgrind on
2026-12-25, in thousand millions:

| Content | Picture | 0.5.0 | 0.6.0 | Now | Now against 0.5.0 |
| --- | --- | ---: | ---: | ---: | ---: |
| sRGB | flashing | 77.5 | 110.3 | 77.2 | -0.4% |
| PQ 10 bit | flashing red | 177.9 | 243.8 | 183.1 | +2.9% |

A counter gives up its packed form at most once in an analysis, so a long video spreads that step over
more frames than these 30.

The search for the count then got cheaper ([issue
1030](https://github.com/martinfrancois/seizurecheck/issues/1030)). The tally counts only pixels that have at least
the runs a tally begins with, and keeps a list of the blocks that hold them. A window adds up its tiles from only
those blocks, and it tries the count of the frame before first. Callgrind counted 152 pictures of *Dominion* (1080p)
from a passage with flashing on 2026-12-26, with all six rule sets and `--threads 24`, in millions of instructions,
at 8a4dae20 (0.7.0) and with [#1065](https://github.com/martinfrancois/seizurecheck/pull/1065) on top:

| Work | 8a4dae20 | With [#1065](https://github.com/martinfrancois/seizurecheck/pull/1065) |
| --- | ---: | ---: |
| In the tally, splitting the pixels by their count | 1,364 | 173 |
| The whole tally | 3,863 | 1,630 |
| The whole run without the waiting threads' search for work | 116,330 | 114,023 |

[#1065](https://github.com/martinfrancois/seizurecheck/pull/1065) also holds a second change: the bits of the strong
transitions between turning points are copied only for frames that have enough of them for a scene change. It has no
count of its own here. The search for work of threads that wait is left out, because it depends on how the threads
happen to run. A passage without flashing gains less, since no tally runs in it.

Two passages of 30 seconds were checked four times with each build, in turn. The median processor time
went from 47.8 s to 46.9 s in the one with this flashing and from 74.0 s to 74.3 s in the other. Runs of
one build lay up to 5% apart under other load, so these times show no loss and no sure gain.

The tally then changed its layout. It kept the bits of the counts of 64 pixels side by side and worked
through them block by block. It now keeps bit 0 of all counts of a band, then bit 1, and so on, and works
only on the bits in use. On the same 152 pictures of *Dominion* the tally went from 890 to 548 million
instructions, with the same number of splits by count (502,899). In four one-minute passages, five runs of
each build in turn under other load on 2026-12-26, its processor time went from 24.4 s to 17.1 s.

In batches the tally counted something that was there already: the bit slices of the counter hold the count of every
pixel, up to 63 runs, at the last frame of the batch. It now takes these counts over and steps them from frame to
frame, and begins only where a pixel is over the limit. Ten one-minute passages of *Dominion* with all six rule
sets, `--threads 8` and both reports, sampled every millisecond on 2026-12-27 on 8 reserved processors, without the
last seconds of each passage: the tally went from 12.7 s to 7.6 s of processor time, out of 1,405 s for the whole
check. The build before was [state 5](#states-of-the-code-between-070-and-100). The build after was not published.
It held an earlier version of this change, before some of its steps were put into one function, and three others
that don't touch the tally's code. Each passage ran once with each build, so the spread between runs isn't known.

### Planes and small buffers that are used again

When this change was made, the published Linux programs used musl's own allocator, which asks the system
for each block of 128 KiB or more and returns it at once. Every new plane of a 1080p frame then cost page
faults. Now they use mimalloc ([ADR 0661](adr/0661-the-musl-programs-allocate-with-mimalloc.md)). Since
[ADR 0660](adr/0660-a-dropped-frame-gives-its-planes-back-to-the-decoders-of-its-file.md) a
dropped frame returns its planes to a pool that all decoders of one check share. Each thread also keeps the
buffers in which the analysis in one pass splits the colours for the red check, before that about 530
new ones per picture, and those for the directions of the changes, about 380 new pairs per picture.

The musl programs of 8a4dae20 and of this change checked cuts of the 1080p *Dominion* on
2026-12-26 with 24 threads, JSON and HTML, each twice in the order before, after, after, before. The
load average was 45 to 59, so elapsed times say nothing. The table gives the mean of the two runs.

| Cut and rule sets | Page faults before | After | Difference | Most memory before | After |
| --- | ---: | ---: | ---: | ---: | ---: |
| 10 s, all six, in one pass (`--memory 8GB`) | 1.06 M | 0.64 M | -40% | 1.32 GB | 1.32 GB |
| 120 s, all six (`--memory 24GB`) | 8.18 M | 7.33 M | -10% | 4.68 GB | 4.69 GB |
| 120 s, Ofcom (`--memory 24GB`) | 3.79 M | 3.13 M | -17% | 3.08 GB | 3.18 GB |

Under Ofcom two runs of the same program differ by 3%, as much as the two programs do. All reports of
a row are the same byte for byte.

The time was measured earlier the same day on the idle machine, with a trial version whose replay had a
pool of its own. It is the median of three runs on the cut of 120 s: 29.0 s before and 28.3 s after
under all six rule sets, 16.5 s and 16.1 s under Ofcom. The most memory differed by 0.2% at most.

The buffers for the least and the most luminance of each block of 16 by 16 pixels were meant to be used
again as well, but nearly every frame took new ones. The pattern check still read a buffer when it was
handed back, because it looks back over the last 32 frames. The buffers now wait until their last reader is
done, and a new frame takes the first free one.

Taking these buffers runs on one thread. So does the step that enters the results of a batch frame by frame,
which holds [the cheaper look at a sample](#flashes-that-move) and hands the buffers back. Pattern scans can
run beside both, and the last parallel step of the batch before can run beside taking the buffers, so a check
may gain less than the figures below.

Both were timed on 2026-12-27 in programs of [state 9](#states-of-the-code-between-070-and-100) and of an earlier
form of [#1190](https://github.com/martinfrancois/seizurecheck/pull/1190) on top of it, with clocks added, with all
six rule sets and `--threads 4`. The later choice of the first free buffer, in place of the oldest only, is not in
these figures. Twelve public clips ran, each on one of four hosted Linux runners and in the order before, after,
after, before, twice. In them 2,176 frames were checked in batches. The figures are the mean time for all twelve
clips:

| Step | Before | After |
| --- | ---: | ---: |
| Entering the results, with the look at the samples | 425.6 ms | 399.7 ms |
| Taking the buffers | 44.5 ms | 22.1 ms |
| The parallel work, including taking the buffers except in the first batch of a series | 32,884.6 ms | 33,019.2 ms |

The parallel work differs more from run to run than the two other steps gain together, so no gain shows
there. Preparing the frames took 3.7% longer, between 8% less and 21% more on the four runners, which
shows no clear difference either.

Each frame of a batch needs two buffers. Of 4,352, the check took 4,254 new ones before and 1,630 after.
The start of a clip always needs new ones, and most of these clips are short.

The analysis also compared the saturated red of two photometric models anew for every batch, and now does it
once for each analysis. That belongs to the planning of a batch, which was only timed together with the wait
for the decoder, so its gain is not known. The time of a whole check was not measured either. The most memory
of a single clip differed by up to about 2% in both directions between the same two programs.

### Fine patterns under WCAG at other sizes than 1080p

[ADR 0055](adr/0055-wcag-fine-balanced-patterns-by-a-block-and-balance-test.md) leaves transitions in
fine patterns out of the count. The sides of its block and of its balance box, in pixels, depend on
the picture's size. The filter that works on words of 64 columns knew only the 4 and 6 pixels of
1920 by 1080. At other sizes one thread wrote the transitions of a frame out pixel by pixel, and the
threads then filtered that frame before the next one. The filter on words now takes each block of up
to 8 pixels and each box of 2 to 16
([issue 1020](https://github.com/martinfrancois/seizurecheck/issues/1020)).

Under the default viewing condition a wide picture of up to 4096 by 2160 pixels stays within that, and
an upright one of 1080 by 1920. Upright pictures of 1440 by 2560 or 2160 by 3840 pixels and pictures of
7680 by 4320 have larger blocks or boxes and still go through the general filter.

Two scenes with all six rule sets, counted with Callgrind for each of 24 threads on 2026-12-26, in
thousand millions of instructions:

| Scene and threads | 0.7.0 | Now |
| --- | ---: | ---: |
| `tears-of-steel-bridge-daylight.mov`, 1280 by 534, all threads | 75.3 to 76.8 | 66.7 to 66.8 |
| of these, the filter and what counts and maps its result | 8.4 | 0.9 |
| the most of these steps on one thread | 2.2 to 3.1 | 0.1 |
| the busiest thread, whatever it did | 5.5 to 9.2 | 3.8 to 5.5 |
| `big-buck-bunny-fast-cuts-1080p30.mp4`, 1920 by 1080, all threads | 808 | 802 |

The first scene, 193 frames, was counted with `--memory 20GB`, three times with 0.7.0 and four times
now. The second, 242 frames, was counted once each with `--memory 2600MB`, so its difference of 0.7% may
be chance. The threads share out the work differently in each run, so the total of the busiest one
varies.

Both builds also ran in turn with 8 threads on 8 reserved processors. With `--memory 20GB` the first
scene took 1.19 to 1.38 s before and 1.09 to 1.25 s now in seven runs each, with medians of 1.35 s and
1.18 s. A clip of 1280 by 720 pixels, `bird-720p.webm`, took 2.46 to 2.73 s before and 2.42 to 2.81 s
now, with medians of 2.56 s and 2.64 s, so it got no faster.
With `--memory 2600MB` neither these two nor the second scene showed a clear difference. The reports of
both builds are the same.

### A flash that is only large in the view

The frame-parallel path analyses up to 7 frames together. Only the last frame of such a batch measures
the flash area for the verdict, so a batch ends before a frame that could go over an area limit. The
warning of [ADR 0533](adr/0533-a-flash-within-the-area-limit-that-is-large-in-the-view-draws-a-warning.md)
has a much smaller area, and in 0.6.0 and 0.7.0 that area ended batches too. The frames were then analysed
one by one ([issue 1015](https://github.com/martinfrancois/seizurecheck/issues/1015)). Now each band
measures the area for the warning inside the batch, and only an area limit ends it.

152 frames of *Dominion* from 1,000 seconds on (1080p, H.264, 25 frames per second), Ofcom alone, 24
threads, counted for each thread with Callgrind on 2026-12-25 and 2026-12-26, in million instructions:

| | 6643b6bf | 0.7.0 | Now | Now against 0.7.0 |
| --- | ---: | ---: | ---: | ---: |
| Batches | 39 | 12 | 39 | |
| Frames analysed one by one | 3 | 102 | 3 | |
| All threads | 69,969 | 66,882 | 54,917 | -17.9% |
| Busiest thread | 9,342 | 5,760 | 2,412 | -58.1% |
| Packing the red flags, on one thread | 525 | 1,444 | 80 | -94.5% |

The excerpt was cut without encoding it again. It holds 224 frames, and the program analyses 152 of them:

```text
ffmpeg -ss 1000 -i <film> -t 6 -map 0:v:0 -c copy <clip>
valgrind --tool=callgrind --separate-threads=yes \
  seizurecheck --threads 24 --memory 20GB --rule-set ofcom --no-html <clip>
```

6643b6bf is the pinned baseline of the speed check. It has no `--no-html`, so its counts include the HTML
report.

The same excerpt and options, but `--threads 12 --memory 40000MB`, 16 runs of each on 2026-12-26 in the
order 0.7.0, now, now, 0.7.0. The 12 processors were kept free of other work:

| | 0.7.0 | Now | Now against 0.7.0 |
| --- | ---: | ---: | ---: |
| Processor time, median | 7.92 s | 6.79 s | -14.3% |
| Processor time, lowest and highest | 7.72 to 8.16 s | 6.61 to 7.08 s | |
| Time, median | 1.23 s | 1.01 s | -17.9% |

After the last frame of a batch, and after each frame analysed alone, `Analyzer::admit_and_count` packs a
flag of saturated red for each pixel into bits. It did so one flag at a time, and now has
`pack_bools_into_bits` pack eight at a time. The row counts both functions.

With all six rule sets, the warning's area ended batches only where 9 frames don't tell which leading edges
count, as at 30 frames per second. It no longer does. In this passage, at 25 frames per second, it never did.
What takes longer there is [issue 1030](https://github.com/martinfrancois/seizurecheck/issues/1030).

Part of that was the warning itself. When the flash area of a frame went over the area for the warning, the
batches of all six rule sets took a whole snapshot of that frame, as for a failure: the leading edges, the relaxed
tier and the balance of rising and falling pixels. The warning needs the number of pixels, which the histogram
already has, and the rectangle around them. Now it gets only those, except in two kinds of batches. One starts over
the area limit. The other can't look back at its earlier frames, as in a video of at most 23 frames per second whose
width is not a multiple of 64.

127 frames of *Dominion* in which this warning is active for 80 frames (1080p, H.264, 25 frames per second), all six
rule sets, 24 threads, counted with Callgrind on 2026-12-26, in million instructions. Threads that only look for
work are left out of the first row:

| | Before | Now | |
| --- | ---: | ---: | ---: |
| All threads | 133,629 | 120,037 | -10.2% |
| Adding up the pixels over the area | 9,190 | 0 | |
| Finding edges that a pause closes | 3,985 | 0 | |

Both programs also had the other repairs of issue 1030. Their JSON and HTML reports are the same byte for byte on six
passages of 20 to 33 seconds. On five of them the best of three runs each took between 10% less and 2% more processor
time, while the computer did other work. That is too uneven to rest on, so the instruction counts are the evidence.

### A frame where everything flashes

Most of a flashing frame's blocks of 64 pixels share their runs, or have starts at the same few
dates. Two steps of the count worked such blocks out pixel by pixel, and now take a block at once
([issue 861](https://github.com/martinfrancois/seizurecheck/issues/861)):

- The starts for ISO 9241-391 are gathered as one word of 64 bits for each date, then noted once.
- The relaxed tier decides its two counts and its start once for a block that shares its runs.

Instructions of `analysis_speed` with all six rule sets, 1 thread and 30 frames, counted with Valgrind
on 2026-12-26 against `8154e494`, in thousand millions:

| Content | Picture | Before | After | |
| --- | --- | ---: | ---: | ---: |
| sRGB | flashing | 77.0 | 60.7 | -21.2% |
| PQ 10 bit | flashing red | 182.7 | 165.3 | -9.5% |
| sRGB | noise | 385.2 | 380.8 | -1.1% |
| sRGB | pan | 159.3 | 159.0 | -0.2% |

### Video at 30 frames per second

Frames are analysed in groups, and until now only while the counting window of one second had at most 26
frames. At 30 frames per second it has 30, so from the second second of a video on each frame was analysed
alone. That was so at the pinned baseline 6643b6bf too, but since then the analysis of a frame alone had
become slower ([issue 1019](https://github.com/martinfrancois/seizurecheck/issues/1019)).

Instructions of the Ofcom rule set for the first 3 seconds of two clips of the
[public reference media](https://github.com/martinfrancois/seizurecheck-reference-media), one thread, counted with
Callgrind on 2026-12-26, in millions:

| | `big-buck-bunny-fast-cuts-1080p30.mp4`, 6643b6bf | Before this change | `lucy-spacecraft-portrait.mp4`, 6643b6bf | Before this change |
| --- | ---: | ---: | ---: | ---: |
| All | 75,673 | 83,873 | 70,892 | 81,204 |
| The map of the flashes, `BandRuns::take_each` and `take_word` | 0 | 4,214 | 0 | 4,700 |
| Changes added up by cells for flashes that move, `Analyzer::track_whole_frame` | 0 | 2,359 | 0 | 2,521 |
| Last place of a failure, `Counter::settle_the_last_place` | 0 | 391 | 0 | 858 |

"Before this change" is version 0.7.0 with [#1041](https://github.com/martinfrancois/seizurecheck/pull/1041) and
[#1067](https://github.com/martinfrancois/seizurecheck/pull/1067). The
three parts are features that came after the baseline. Leaving out the map and the last place takes away 4,220 and
521 million on the first clip and 4,720 and 1,280 on the second, so together with the cells they are about 85% of
the added work.

What changed:

- Groups count windows of up to 44 frames in the bit slices that exist
  ([ADR 0680](adr/0680-groups-of-frames-count-windows-of-up-to-44-frames-in-bit-slices.md)). The width of
  the picture must be a multiple of 64.
- The changes of a cell are counted 8 pixels at a time, read as one word. The compiler compared the pixels
  one by one before, also where nothing changed.

Processor time as a share of the time before this change, on GitHub's Linux runners on 2026-12-26: all programs
in turn on the same runner after a minute of warm-up, JSON and HTML reports on, the median of 5 rounds with all
six rule sets and of 7 with Ofcom.

| Clip | Rule sets | Threads | 6643b6bf | With this change |
| --- | --- | ---: | ---: | ---: |
| `big-buck-bunny-fast-cuts-1080p30.mp4` | all six | 4 | 77.6% | 51.5% (51.2 to 52.0) |
| `big-buck-bunny-fast-cuts-1080p30.mp4` | all six | 24 | 76.4% | 51.2% (50.7 to 51.6) |
| `big-buck-bunny-fast-cuts-1080p30.mp4` | Ofcom | 4 | 86.1% | 67.2% (66.9 to 68.1) |
| `big-buck-bunny-fast-cuts-1080p30.mp4` | Ofcom | 24 | 83.6% | 65.3% (64.4 to 66.5) |
| `big-buck-bunny-fast-cuts-1080p30.mp4` | Ofcom | 1 | 91.1% | 98.2% (97.1 to 100.2) |
| `lucy-spacecraft-portrait.mp4`, 1,080 wide | all six | 4 | 76.8% | 97.9% (97.8 to 98.5) |
| `lucy-spacecraft-portrait.mp4`, 1,080 wide | all six | 24 | 74.6% | 98.0% (97.7 to 98.3) |
| `lucy-spacecraft-portrait.mp4`, 1,080 wide | Ofcom | 4 | 83.1% | 101.3% (96.9 to 109.5) |
| `lucy-spacecraft-portrait.mp4`, 1,080 wide | Ofcom | 24 | 82.7% | 98.0% (95.9 to 102.4) |
| `lucy-spacecraft-portrait.mp4`, 1,080 wide | Ofcom | 1 | 88.2% | 98.8% (97.3 to 101.7) |
| `tears-of-steel-bridge-daylight.mov`, 24 fps | all six | 4 | 83.1% | 100.0% (99.1 to 100.2) |
| `tears-of-steel-bridge-daylight.mov`, 24 fps | all six | 24 | 85.9% | 100.8% (99.8 to 101.1) |
| `tears-of-steel-bridge-daylight.mov`, 24 fps | Ofcom | 4 | 102.2% | 99.8% (99.2 to 100.2) |
| `tears-of-steel-bridge-daylight.mov`, 24 fps | Ofcom | 24 | 101.4% | 100.1% (99.4 to 101.0) |
| `tears-of-steel-bridge-daylight.mov`, 24 fps | Ofcom | 1 | 95.4% | 99.6% (98.0 to 101.0) |

Peak memory of the first clip with 4 threads fell from 2,562 to 1,906 MiB with all six rule sets, and from 1,232
to 1,065 MiB with Ofcom. The instructions of the first table fell to 81,960 and 79,238 million. With all six rule
sets on one thread, the first clip takes 304,402 million in place of 310,833 and the second 224,143 in place of
229,249. At 6643b6bf they took 275,316 and 188,559 million.

The JSON and HTML reports are the same byte for byte before and after, on seven clips at 24, 25, 30 and 60 frames
per second with 1, 2, 4 and 24 threads.

What stays: on a picture whose width is no multiple of 64
([issue 1100](https://github.com/martinfrancois/seizurecheck/issues/1100)), and with `--threads 1`, frames are still analysed
alone. There the map of the flashes was the largest part of the difference when this was measured
([issue 1075](https://github.com/martinfrancois/seizurecheck/issues/1075)). Since then the map reads which runs start
from the count ([ADR 0608](adr/0608-the-map-of-the-flashes-adds-up-the-runs-the-count-starts.md)).

### The tests of the tiles of a frame in vectors

The pattern check keeps a tile of 16 by 16 pixels only where its stripes agree. Three steps on the way
there looked at one tile or one pixel at a time, and now do the same sums on 8 or 16 values at once,
in safe code that the compiler turns into vectors:

* The bound on the stripes of the tiles that can still be kept, taken again and again while the
  search reads its lines, adds up a row of tiles at a time.
* The tests on the strong chains, which find the tiles with fine stripes and those that may be
  a checkerboard, read 16 pixels of each direction together.
* The parts of a line that lie in marked tiles come from shifts of one word of bits per row, column
  or diagonal of tiles, where the check before walked along the line tile by tile.

Each step gives the same numbers as before, so no limit and no order of the search changes. Random
tests compare each with the plain way.

In programs of their own on 2026-12-27, on a machine with other work, so that only the size of the
difference counts: the bound took 8 µs instead of 124 for a 1080p frame, the tests of a tile a third
to a fifth of the time, and the parts of all lines of a 1080p frame 0.12 to 0.19 ms instead of 1.3 to
1.6.

The whole program was measured the same day on hosted runners, with the release builds of
[state 5](#states-of-the-code-between-070-and-100) and of this change, all six rule sets, JSON and HTML. The two
excerpts of *Tears of Steel* have 192 frames each, from 2:00 and from 7:00, scaled to 1920 by 1080. Film grain gives
the search more edges to read, so they were measured again with grain from the `noise` filter of FFmpeg (`c0f=t+u`).
The programs ran in the order before, after, after, before, each six times without grain and ten times with it. With
`--memory 17GB` and 4 threads the full parallel pass runs, as on a computer with enough memory. Cachegrind counted
the instructions of the first 36 frames in the same pass:

| Full parallel pass | Grain | Processor seconds before | After | Difference | Instructions |
| --- | ---: | ---: | ---: | ---: | ---: |
| from 2:00 | none | 15.30 | 15.43 | +0.8% | 0.0% |
| from 7:00 | none | 18.57 | 17.96 | -3.3% | -1.6% |
| from 2:00 | 10 | 22.19 | 21.98 | -0.9% | 0.0% |
| from 7:00 | 10 | 25.74 | 25.15 | -2.3% | -3.7% |

Only in the last row do the times of the two programs not overlap. The excerpt from 2:00 gains
nothing. With `--memory 6GB` the small parallel pass runs instead:

| Small parallel pass | Grain | Processor seconds before | After | Difference |
| --- | ---: | ---: | ---: | ---: |
| from 2:00 | none | 16.83 | 16.58 | -1.5% |
| from 7:00 | none | 21.00 | 20.73 | -1.3% |
| from 2:00 | 10 | 31.37 | 30.98 | -1.2% |
| from 7:00 | 10 | 37.75 | 36.69 | -2.8% |
| from 2:00 | 25 | 32.76 | 32.71 | -0.1% |
| from 7:00 | 25 | 53.73 | 53.29 | -0.8% |

Here only the fourth row doesn't overlap. Rows with different grain ran on different processors, so
compare times only within a row. On one thread, which measures one frame after the other, the first 36
frames take 3.4% and 3.0% fewer instructions without grain, and 3.3% and 3.2% fewer with grain 10.

The reports with 1, 4 and 24 threads are the same byte for byte in both passes. The peak memory is at
most 2% higher.

### The luminance of two models with named instructions

With all six rule sets, 8-bit video is measured with two photometric models at once: three table entries
of 16 bytes are added up for each pixel, and the sums are written with 32 bits and with 16 bits. On x86-64 that
loop now names its SSE2 instructions with the crate `wide`
([ADR 0681](adr/0681-explicit-vector-instructions-come-from-the-crate-wide.md)), and finds the lowest and the
highest luminance of 16 pixels on the way. SSE2 has no minimum of 32-bit integers, so the loop takes that of
floats whose bits have the same order. The loop alone takes 66 to 72% of the time it took before.

Processor time of the whole check against [state 5](#states-of-the-code-between-070-and-100), on GitHub's Linux
runners on 2026-12-27: clips of the [public reference
media](https://github.com/martinfrancois/seizurecheck-reference-media), 4 threads, JSON and HTML reports on, 24
pairs of runs for each clip (22 for the last) after a warm-up, with the program that runs first changing from pair
to pair. The change is the mean of the pairs with its standard error.

| Clip | Before | Change |
| --- | ---: | ---: |
| `tears-of-steel-dark-interior.mov` | 5.24 s | -1.41% ± 0.19 |
| `sintel-cave-dark.mkv` | 7.02 s | -0.83% ± 0.10 |
| `big-buck-bunny-fast-cuts-1080p30.mp4` | 28.57 s | -0.81% ± 0.09 |
| `tears-of-steel-credits-crawl.mov` | 21.23 s | -0.80% ± 0.08 |
| `tears-of-steel-bridge-daylight.mov` | 9.42 s | -0.52% ± 0.36 |
| `tears-of-steel-street-pan.mov` | 23.13 s | -0.50% ± 0.09 |
| `big-buck-bunny-fade-to-black-1080p30.mp4` | 35.24 s | -0.43% ± 0.08 |
| `big-buck-bunny-meadow-1080p60.mp4` | 123.49 s | +0.06% ± 0.26 |

The loop does not run on the last clip: at 60 frames per second the program does not take the batched pass the
loop belongs to, and a profile of the clip shows it nowhere. Its +0.06% compares the rest of two builds. On the
other seven the loop takes 2.9 to 9.2% of the processor time, and their mean is -0.76%. The reports of all eight
are the same byte for byte before and after with 1, 4 and 24 threads. Other processors run the same loop as
before.

On ten one-minute passages of a feature film in HD the whole check took 0.66% ± 0.21 less processor time, and
the reports were the same. That is the mean of the passages with its standard error, from four runs of each
program for each passage, on 16 reserved processors of an Intel Core Ultra 9 285, in changing order after a
warm-up. Single passages changed by -1.74% to +0.40%. The program had `--memory 14GB`, which gives the [small
parallel pass](adr/0651-a-parallel-pass-with-few-frames-at-once-runs-with-little-more-memory.md). The full pass was
not measured.

### The last frames of a batch in planes

A batch of all six rule sets reads red, green and blue as a plane each. It joined them into pixels for the two or
three frames that the next batch reads again, and that batch split them again. It also measured the luminance of these
frames into a small buffer and copied it into the plane that is kept. The kept frames now stay in planes, and
their luminance is measured where it is kept
([ADR 0683](adr/0683-the-last-frames-of-a-batch-stay-in-planes.md)).

On ten one-minute passages of a feature film in HD the whole check took 1.67% ± 0.21 less processor time against
[state 9](#states-of-the-code-between-070-and-100), and less on each of them (0.65% to 2.81%). The elapsed time fell
by 0.91% ± 0.42, but rose on three passages, by up to 0.85%. These are means of the passages with their standard
error, from four runs of each program for each passage, on 16 reserved processors of an Intel Core Ultra 9 285, in
changing order after a warm-up, on 2026-12-27. The mean peak memory was 0.09% higher, and 1.43% (26 MiB) higher on
the passage where it rose most.

These runs had `--memory 14GB`, which gives the [small parallel
pass](adr/0651-a-parallel-pass-with-few-frames-at-once-runs-with-little-more-memory.md) with batches of 4 frames. The
full pass has batches of 20, keeps frames for the next batch less often, and was not measured. Its gain is probably
smaller. The small batches may also be why the saving is larger than samples of the steps that went away had
suggested, but that was not checked.

Processor time on GitHub's Linux runners the same day, measured as for [the luminance of two
models](#the-luminance-of-two-models-with-named-instructions) with 24 pairs of runs for each clip. This version
still had one more call, which these checks never reach:

| Clip | Before | Change |
| --- | ---: | ---: |
| `tears-of-steel-dark-interior.mov` | 8.22 s | -0.68% ± 0.10 |
| `tears-of-steel-street-pan.mov` | 22.17 s | -0.42% ± 0.07 |
| `big-buck-bunny-fast-cuts-1080p30.mp4` | 19.07 s | -5.09% ± 0.10 |

The JSON and HTML reports of the clips are the same byte for byte with 1, 4 and 24 threads, and so are the JSON
reports of the passages with 16. Why the last clip gains so much more than the others was not looked into.

### The allocator of the Linux programs

The musl programs of a release allocate with mimalloc
([ADR 0661](adr/0661-the-musl-programs-allocate-with-mimalloc.md)). On 2026-12-26 four programs from the
same code checked 120 s of the 1080p *Dominion* on the idle machine with 24 threads and `--memory 24GB`,
each three times. The table gives the median time and the means of the rest. mimalloc was 3.3.2.
The figures of 3.7.3 are below it.

| Rule sets and program | Time | User | System | Page faults | Most memory |
| --- | ---: | ---: | ---: | ---: | ---: |
| All six, musl | 29.0 s | 407 s | 33 s | 7.88 M | 4.28 GB |
| All six, musl with ADR 0660 | 28.3 s | 408 s | 32 s | 7.11 M | 4.28 GB |
| All six, that and mimalloc | 26.7 s | 401 s | 16 s | 5.78 M | 4.47 GB |
| All six, glibc without ADR 0660 | 26.3 s | 395 s | 17 s | 5.92 M | 4.34 GB |
| Ofcom, musl | 16.5 s | 200 s | 12 s | 3.24 M | 2.85 GB |
| Ofcom, musl with ADR 0660 | 16.1 s | 199 s | 11 s | 2.71 M | 2.85 GB |
| Ofcom, that and mimalloc | 15.3 s | 196 s | 7 s | 1.96 M | 2.99 GB |
| Ofcom, glibc without ADR 0660 | 15.2 s | 195 s | 7 s | 2.40 M | 2.81 GB |

The JSON reports of a rule set are the same byte for byte.

On 2026-12-29 the program with mimalloc 3.7.3 and the settings of ADR 0661, before its last three changes, was
compared with the same code on musl's allocator. Three clips of 10 seconds from *Tears of Steel*, scaled to 1920
x 1080 at 25 frames per second, were checked under all six rule sets with both reports and `--threads 24`, on
GitHub's machines with 4 processors. A is the film from 10:50, C the same with white bars drawn over it, and B
the film from 0:44. `--memory` chose the pass. Each clip ran on three machines, twice with each program. The
peak is the highest of the six runs. The time is the range over the three machines, because they were not
equally fast.

| Clip and pass | Peak, musl | Peak, mimalloc | Difference | Time |
| --- | ---: | ---: | ---: | ---: |
| A, full parallel pass (20 GB) | 2,517 MiB | 2,645 MiB | +5.1% | -7.3 to -6.2% |
| A, small parallel pass (4.1 GB) | 1,664 MiB | 1,804 MiB | +8.4% | -4.0 to -3.0% |
| A, one pass (3.3 GB) | 1,312 MiB | 1,348 MiB | +2.7% | -2.7 to -0.5% |
| B, full parallel pass (20 GB) | 2,357 MiB | 2,566 MiB | +8.9% | -6.4 to -4.1% |
| B, small parallel pass (4.1 GB) | 1,562 MiB | 1,705 MiB | +9.2% | -4.4 to -2.4% |
| B, one pass (3.3 GB) | 1,311 MiB | 1,345 MiB | +2.6% | -4.2 to -1.2% |
| C, full parallel pass (20 GB) | 2,922 MiB | 3,072 MiB | +5.1% | -4.9 to -4.2% |
| C, small parallel pass (4.1 GB) | 1,784 MiB | 1,959 MiB | +9.8% | -4.2 to -3.3% |
| C, one pass (3.3 GB) | 1,320 MiB | 1,352 MiB | +2.4% | -1.9 to -1.4% |

On each machine all 12 runs of a clip gave the same JSON and HTML reports byte for byte. Each machine made the
clips itself. For each clip the reports of one machine differed from those of the other two, with both programs
alike.

```sh
# Clip A. Clip B has -ss 44. Clip C has -ss 650 and, after setsar=1,
# drawgrid=w=20:h=4000:t=10:c=white:enable='lt(mod(t\,2)\,0.8)'
ffmpeg -ss 650 -t 10 -i https://media.xiph.org/mango/tears_of_steel_1080p.webm -map 0:v:0 \
  -vf "scale=1920:1080,fps=25,setsar=1,setparams=range=tv:color_primaries=bt709:color_trc=bt709:colorspace=bt709,format=yuv420p" \
  -c:v libx264 -preset fast -crf 14 -color_range tv -colorspace bt709 -color_primaries bt709 -color_trc bt709 clip.mp4
seizurecheck --threads 24 --memory 20GB --json report.json --html report.html clip.mp4
```

The clips flash or hold stripes. Check them without playing them.

If the picture of a video gets smaller partway, a parallel first pass is given up and the check starts again in
one pass. Before every analysis the program gives back all that waits. To see what that saves here, the same
three clips got such an end. They ran three times each with 4 and with 24 threads, with that line of the code
and without it. The table has the range over the three clips.

| Memory and threads | Held when the one pass starts, without | With | Peak of the one pass, without | With |
| --- | ---: | ---: | ---: | ---: |
| 20 GB, 24 threads | 1,985 to 2,541 MiB | 137 to 140 MiB | 2,071 to 2,724 MiB | 1,392 to 1,465 MiB |
| 20 GB, 4 threads | 1,465 to 2,208 MiB | 108 to 120 MiB | 1,848 to 2,254 MiB | 1,345 to 1,421 MiB |
| 4.1 GB, 24 threads | 1,751 to 1,861 MiB | 128 to 138 MiB | 1,834 to 1,938 MiB | 1,390 to 1,463 MiB |
| 4.1 GB, 4 threads | 1,555 to 1,610 MiB | 115 to 119 MiB | 1,640 to 1,681 MiB | 1,343 to 1,419 MiB |

The first pass has a peak of its own, which this doesn't change. With 4.1 GB the median peak of the whole check
fell by 1 to 5%. With 20 GB the first pass has the highest peak in all but one run, so there the saving doesn't
show. The reports were the same with and without it.

A damaged picture that several decoder threads can't read starts the check again on one decoder thread, with
another parallel pass. A drawn clip of 2 seconds in 1080p ProRes 4444, stripes 4 pixels wide at 60 frames per
second with a damaged picture near the end, ran on 24 threads with the least memory for the small parallel pass.
A file damaged like this gets no verdict, with or without that line of the code.

| Case, rule sets and memory | Runs each | Median peak of the whole check, without | With | Without, higher by |
| --- | ---: | ---: | ---: | ---: |
| Damaged, all six, 4,345 MB | 3 | 3,261 MB | 3,203 MB | 1.8% |
| Damaged, NHK/JBA alone, 1,857 MB | 5 | 1,414 MB | 1,372 MB | 3.1% |
| Larger picture, all six, 4,080 MB | 3 | 3,399 MB | 3,368 MB | 0.9% |
| Larger picture, NHK/JBA alone, 1,591 MB | 5 | 1,510 MB | 1,494 MB | 1.1% |

The larger picture comes after 2 seconds of the same stripes in 960 x 540, in one H.264 file. The check then
starts again at 1080p, also with another parallel pass, and has a third analysis in one pass after it. The
highest single run took 95.9% of the memory it was given without that line and 95.1% with it.

The program was then compared with musl's allocator on the clip with the larger picture and on its second part
alone, on GitHub's machines with 4 processors. Each ran five times, under all six rule sets three times, without
an HTML report. The table has the median peak in % of the memory given, and the highest in brackets.

| Rule set and threads | Larger picture, musl | Mimalloc | 1080p alone, musl | Mimalloc |
| --- | ---: | ---: | ---: | ---: |
| NHK/JBA, 24 threads, 1,591 MB | 85.2% (85.7%) | 93.8% (94.3%) | 83.7% (83.8%) | 90.1% (92.0%) |
| NHK/JBA, 8 threads, 1,591 MB | 82.0% (82.0%) | 86.1% (86.2%) | 80.1% (80.1%) | 83.2% (83.6%) |
| Ofcom, 24 threads, 1,519 MB | 86.0% (86.0%) | 93.6% (94.0%) | 84.2% (84.2%) | 90.3% (90.6%) |
| All six, 24 threads, 4,080 MB | 77.8% (77.9%) | 82.3% (82.8%) | 76.3% (76.4%) | 80.4% (80.7%) |

So mimalloc brings the peak nearer to the limit, by 4.4 to 8.7 points for the larger picture on 24 threads. No
run went above the limit, and the JSON reports were the same.

In the last two tables every run had the least memory for the small parallel pass. That start has since gone up by
30 bytes per pixel
([ADR 0661](adr/0661-the-musl-programs-allocate-with-mimalloc.md#the-small-parallel-pass-starts-later)). With
4.1 GB a 1080p video under all six rule sets now runs in one pass, and needs 4.2 GB for the small parallel one.
The program with the new start ran the clips again:

| Clip, 24 threads | Memory given | Runs | Highest peak | Of the memory |
| --- | ---: | ---: | ---: | ---: |
| Larger picture, NHK/JBA | 1,653 MB | 5 | 1,504 MB | 91.0% |
| Larger picture, Ofcom | 1,581 MB | 5 | 1,425 MB | 90.1% |
| Larger picture, all six | 4,142 MB | 5 | 3,388 MB | 81.8% |
| Larger picture and two pairs of close frames, all six | 4,142 MB | 3 | 3,739 MB | 90.3% |

With 1 MB less each of the four took one pass for the larger picture, with the same JSON report. Its peak was 0.2 to
0.3 GB lower. These clips took about as long in one pass. Stripes that flash over the whole picture gain little or
nothing from the small parallel pass, unlike ordinary video.

Eleven more clips, from 480 by 360 to 1920 by 1080, ran with amounts of memory between the old and the new start:
under all six rule sets, Ofcom alone and NHK/JBA alone, on 4 and 24 threads, with 1 MB less than the new start and
with the middle between the two. The program with the old start took the small parallel pass, the one with the new
start one pass. In all 132 comparisons the exit code, the summary, the JSON report and the HTML report were the same.

### Pictures of the HTML report

The HTML report shows the first and the last frame of each failure
([ADR 0454](adr/0454-a-failure-shows-its-first-and-its-last-frame.md)) and marks the pixels over the
limit of the first three failures of each rule set
([ADR 0511](adr/0511-the-report-marks-the-pixels-over-the-limit-from-a-second-count.md)). On
2026-12-23 builds of fd028f0e and of the change checked a generated file on 8 threads of a machine
with 24. It has 5,350 frames and 87 failures. The load average was 30 to 40, so elapsed times say
little and work was counted instead, in builds that print a line for each picture decoded, each PNG
encoded and each frame counted again.

| | First frame only | First and last frame, and marks |
| --- | ---: | ---: |
| Pictures decoded | 5,349 | 6,139 |
| Frames counted again | 0 | 238 |
| PNG images encoded | 32 | 72 |
| Size of the HTML report | 23.2 MB | 48.4 MB |
| Processor time, mean of 4 | 91.8 s | 99.4 s |
| Most memory held | 1,440 to 1,512 MiB | 1,459 to 1,488 MiB |

All eight runs exited with 1 and wrote the same JSON report. With `--no-html` both builds decoded
5,349 pictures and counted none again. A file of 1,000 frames without a failure decoded 999 pictures
and gave the same HTML report size with both. No feature film was measured. The second count has
since started one frame earlier in each of its three stretches and leaves out flashes that move. That
was not measured.

```sh
ffmpeg -f lavfi -i "color=c=0x808080:s=1280x720:r=25:d=214" \
  -vf "noise=alls=6:allf=t,drawbox=x=240:y=135:w=800:h=450:color=0x202020:t=fill,drawbox=x=240:y=135:w=800:h=450:color=0xe0e0e0:t=fill:enable='gte(t\,10)*lt(mod(t-10\,20)\,2)*mod(n\,2)'" \
  -c:v libx264 -preset veryfast -b:v 4M -g 250 -pix_fmt yuv420p -color_range tv \
  -colorspace bt709 -color_primaries bt709 -color_trc bt709 long-bursts.mp4
seizurecheck --threads 8 --json report.json --html report.html long-bursts.mp4
```

The file flashes. Check it without playing it.

On 2026-12-26 the images moved to the fast level of the `png` crate
([ADR 0670](adr/0670-the-still-frames-are-compressed-at-the-fast-level.md)). Two passages of 30
seconds from *Dominion*, 1080p H.264 at 25 frames per second, were checked with all six rule sets, an
HTML report and `--threads 24 --memory 20GB`: 8a4dae20 (0.7.0) and this change in turn, three times each,
both built with glibc and line tables on a machine with 24 threads.

| Median of 3 | Passage A | Passage B |
| --- | ---: | ---: |
| Processor time, 8a4dae20 | 73.2 s | 112.4 s |
| Processor time, this change | 70.8 s | 108.3 s |
| HTML report, 8a4dae20 | 12,688,212 bytes | 36,767,496 bytes |
| HTML report, this change | 14,038,156 bytes | 38,422,300 bytes |

The load average was about 30, so elapsed times say nothing here. Most of the time beyond the
analysis is the second count for the marks. A film has the same number of marks and far more pictures:
by the time for one image or for one byte, the 4,717 of the film report above take an estimated 430 to
630 s at the old level and about 20 s at the new one. No feature film was measured.

In a two-hour film in 1080p with all six rule sets on 24 threads, the second count for the marked
pictures took 5.2 s and 55 s of processor time after the replay in the build of the table with all steps
above, and about 6 s in the build right before the next change. Now a stretch of it starts each
time a worker of the replay has ended, in the place of that worker
([ADR 0675](adr/0675-marked-pixels-are-counted-in-the-place-of-ended-replay-workers.md)). On six made-up
videos of 54 s that and the report beside the count saved 0.5% of the time of the whole check with 8 threads, with the
same peak memory.
Counting beside the whole replay was tried and raised the peak by up to 26%, see the
[rejected attempts](#unsuccessful-and-rejected-optimizations).

Where the detailed replay finds a pattern failure on 8 threads or more, with
enough memory for the full parallel pass, the last frame of that failure normally needs no reading of its own
([ADR 0671](adr/0671-the-replay-hands-out-the-last-frame-of-a-pattern-failure.md)). In that film the reading of
missing still frames fell from 8.1 to 2.5 s ([the steps](#full-dominion-before-version-100)). It did not go away, because some were still
read again.

Those 2.5 s probably came from the memory set aside for the pictures. It is what the analysis leaves: with six
rule sets at 1080p on 24 threads the analysis then reserved 16.8 GB and 0.7 GB for longer queues, so 20 to 21 GB
free left 2.5 to 3.5 GB. Since [ADR 0684](adr/0684-the-queues-of-the-first-pass-hold-one-batch.md) the longer queue
takes 0.1 GB. The pictures of that film came to at most 3.9 GB, by what the check wrote to the disk, where those read
again count twice. When they need more than is set aside, the oldest are dropped and read again, though all of
them wait on the disk. Pictures on the disk no longer count as memory
([ADR 0674](adr/0674-pictures-on-the-disk-do-not-count-as-memory.md)). The
[final check of the film](#full-dominion-at-version-100) has this change, but its steps were not timed.

### A rising red share from the code values

On 8-bit video under BT.1886 the red check tells from the code values alone that the red share of a pixel lies above
its lowest one so far ([ADR 0690](adr/0690-a-rising-red-share-is-told-from-the-code-values.md)). On 2026-12-27 the
programs of [state 5](#states-of-the-code-between-070-and-100) without and with this change, release builds with
glibc and line tables, checked clips of the [real footage](reference-set/real-footage.md) on GitHub's Linux runners,
each clip on one runner, in turn, ten times each, with `--threads 24 --memory 8GB` and both reports. Processor time
is user and system time together. The share is the median of the ten pairs, with the lowest and the highest.

| Clip | Rule sets | Before | After | After as a share of before |
| --- | --- | ---: | ---: | ---: |
| `sintel-cave-dark.mkv` | all six | 7.38 s | 7.02 s | 95.1% (94.3 to 95.7) |
| `tears-of-steel-dark-interior.mov`, three times in a row | all six | 24.74 s | 23.71 s | 95.9% (95.5 to 96.5) |
| `tears-of-steel-bridge-daylight.mov` | all six | 11.56 s | 11.17 s | 97.1% (95.2 to 98.4) |
| `big-buck-bunny-fast-cuts-1080p30.mp4`, three times in a row | all six | 64.25 s | 62.62 s | 97.6% (97.0 to 98.7) |
| `tears-of-steel-street-pan.mov`, three times in a row | all six | 49.76 s | 49.79 s | 100.4% (95.9 to 104.5) |
| `tears-of-steel-street-pan.mov`, made warm (2,500 K), with noise | all six | 15.39 s | 15.11 s | 98.3% (97.4 to 99.0) |
| | WCAG and Ofcom | 23.89 s | 24.34 s | 102.0% (101.3 to 102.5) |
| one frame of `tears-of-steel-street-pan.mov` held for 115, with 3% of the pixels brighter in each | all six | 9.03 s | 8.91 s | 98.6% (96.5 to 100.7) |
| | WCAG and Ofcom | 10.61 s | 10.82 s | 101.9% (92.6 to 105.3) |

The warm and the still picture were made to be hard for the new test. With only WCAG and Ofcom the check
of the warm picture takes 2% longer. The likely reason, not measured, is that two detectors that run
side by side shared one reading of the light before, and one with steps is now tested by itself.
The still picture shows no clear change there. Two rule sets take longer than all six on these two
pictures, probably because only a check of all six analyses such frames in groups
([ADR 0401](adr/0401-all-six-band-persistent-batching-and-bit-sliced-counters.md)). The
reports and exit codes of all runs were the same byte for byte, also with 1 and 4 threads.
The final form of the change differs from the measured one in tests and notes only.

### Writing the pictures of the HTML report

In the run of the whole *Dominion* with all six rule sets
([above](#full-dominion-before-version-100)), the end of the check kept about half a processor busy for
7 s while one thread wrote the HTML report.

On 2026-12-27 a throw-away test, which is not in the repository, wrote a report in release mode with 5,000
made-up pictures of 400 kB, read from one file in the order of the rule sets, which is not the order of
the file. The file was dropped from the page cache before each run. The machine had 24 threads and little
other work. The report has 2.7 GB. The runs took turns, three of each kind.

| | One thread | Four helpers, at most 8 pictures wait ([ADR 0672](adr/0672-the-pictures-of-the-html-report-are-encoded-ahead-of-the-writer.md)) | Four helpers, at most 16 wait |
| --- | ---: | ---: | ---: |
| Time | 4.9, 5.9 and 6.8 s | 2.7, 2.9 and 3.4 s | 3.5, 3.5 and 3.6 s |

So room for more than 8 pictures brought nothing while the helpers took turns to read. While other work
ran on the same machine, one thread took 6.7 to 10.2 s and the helpers with 8 pictures 5.9 to 6.7 s,
again three runs each.

Two trials showed less. On a hosted runner, whose disk is slower, it took 11.3 to 11.5 s with one thread and
10.7 to 11.0 s with helpers. With 7,000 pictures and room for 16, when the first machine was short of
memory, it took 8.4 and 11.8 s with one thread, 8.4 and 9.4 s with helpers.

On the evening of 2026-12-27 a trial build (musl, `mimalloc` 3.7.2) of
[state 7](#states-of-the-code-between-070-and-100) with most of the changes of state 9 and the helpers checked the
whole film with all six rule sets and 24 threads in 993 s, on a machine with little other work. Writing the report
of 6.0 GB took about the last 7 s. In the first two of them the last look at the file ran beside it. After that the
writer and the four helpers together kept about one processor busy, so they mostly waited. The helpers still took
turns to read from the file of the pictures. [ADR
0677](adr/0677-the-pictures-of-the-html-report-are-read-side-by-side.md) ends that.

A throw-away test like the first one wrote a report of 5.8 GB with 24 threads that evening. It has 7,000
made-up pictures, 3.85 GB in all, and shows 972 of them twice. The kinds took turns, in the opposite order in
every second round. Other work ran on the machine the whole time (load average 8 to 16), so the times of one
kind differ a lot.

| | Round 1 | Round 2 | Round 3 | Round 4 |
| --- | ---: | ---: | ---: | ---: |
| Four helpers that take turns to read | 22.9 s | 15.0 s | 11.8 s | 13.0 s |
| Four helpers that read at the same time | 8.7 s | 9.5 s | 4.4 s | 8.7 s |
| Eight helpers that read at the same time, at most 16 pictures wait | 4.3 s | 7.9 s | 3.3 s | 5.5 s |
| Four helpers that read at the same time, the pictures already in memory | 6.3 s | 5.9 s | 7.8 s | 8.3 s |

The pictures of the first three kinds were not in memory when the writing began. Helpers that take turns were
not timed with the pictures in memory. At the end of a check most of them are probably still there, so the
check of a film probably gains less. That is not measured. Starting to write the report to the disk early,
with four helpers that read at the same time, showed no clear gain: 17.6 s instead of 8.7 s in the first
round, and 6.3, 4.3 and 8.2 s instead of 9.5, 4.4 and 8.7 s in the others.

With `--threads` 4 or more the report is written while the marked pixels are still counted
([ADR 0675](adr/0675-marked-pixels-are-counted-in-the-place-of-ended-replay-workers.md)). On 2026-12-28 a trial build
with this and the early count of the marked pixels checked the whole film with all six rule sets and 24 threads in
952.6 s. The same program without both took 960.4 s, one check each on a machine with little other work. From the end
of the replay to the end of the check it was 5.7 s instead of 10.9 s. The rest of the difference is spread between two
checks.

### Rectangles near the limit of extended flashing

A check of all six rule sets analyses frames in groups. For the warning for extended flashing it measured the
rectangle around the pixels near the limit in nearly every frame. Now it does so only for frames that the warning
counts as near the limit. Of a frame that can only join the open warning it reads only the pixels outside of the
rectangle that this warning has already, unless another reading needs them all. A group that can't read the counts
of its earlier frames again measures the rectangle for more frames, and always the whole of it. The comment at
`ExtendedFlashingState::bounds_needed` has the proof. On 2026-12-27 release builds with glibc of
[state 5](#states-of-the-code-between-070-and-100) and of an earlier version of this change, which reads the same
pixels, checked clips of the [real footage](reference-set/real-footage.md) on GitHub's Linux runners, each clip on
one runner, in turn, ten times each, with all six rule sets, `--threads 24 --memory 8GB` and both reports. Processor
time is user and system time together, here the median of the ten runs. The share is the median of the ten pairs,
with the lowest and the highest, so it can differ a little from the share of the two medians.

| Clip | Before | After | After as a share of before |
| --- | ---: | ---: | ---: |
| `big-buck-bunny-fast-cuts-1080p30.mp4`, three times in a row | 64.25 s | 63.29 s | 98.4% (97.5 to 99.5) |
| `tears-of-steel-bridge-daylight.mov` | 11.56 s | 11.49 s | 98.7% (96.9 to 101.4) |
| `tears-of-steel-dark-interior.mov`, three times in a row | 24.74 s | 24.48 s | 99.0% (98.7 to 99.3) |
| `sintel-cave-dark.mkv` | 7.38 s | 7.32 s | 99.2% (97.6 to 100.1) |
| `tears-of-steel-street-pan.mov`, three times in a row | 49.76 s | 50.61 s | 100.7% (97.5 to 105.4) |

The median is 0.8% to 1.6% lower on four clips. On two of them, and on the street pan, whose median is 0.7%
higher, the spread reaches past 100%. The reports and exit codes of all runs were the same byte for byte,
also with 1 and 4 threads.

## Special ways that stay beside a general one

The pattern scans, the flash counters and the red-share certification held many copies of the same
work, each written for one case. Copies that differed only in the case now share one piece of code.
The ways below stay apart. Before you add another one, check whether a type parameter or a shared
helper does the job, and before you join two of these, read why they are apart.

### Pattern scans

* **`scan_fast.rs` beside `scan_q.rs`.** The first reads the 32-bit light values, the second
  16-bit ones. The 16-bit scan is the reason that a feature film with all six rules stays affordable
  ([ADR 0402](adr/0402-quantized-row-major-pattern-bounding-and-compaction.md)), but it can hold
  neither the light range of HDR video nor every threshold, and `FastLaneLimitsQ::try_new` then
  sends the frame to the 32-bit scan. Their lanes, edges and tie rules differ in type and in
  meaning, because a 16-bit difference at the limit must be looked up again in the exact values.
* **`scan_row_chunk_cross_q` beside `handle_crossing_scalar_one_q`.** Both take a line over an edge
  one sample at a time. The first walks a chunk of a row, where the next sample is the next value in
  memory. The second finishes one of eight lines of a strip from the sample at which the strip's
  vectors stopped. One shared step would put a call or a check into the scan's hot code, which has to
  fit into 32 KiB of instruction cache (see the rejected attempt on `scan_row_slice_step8_core_q`
  below).
* **The rising and the falling branch of one step.** `take_pair` and the two functions above hold
  mirrored branches for a line whose last edge rose and one whose last edge fell. In the two functions
  each branch is a loop of its own that knows the direction, so that no sample has to ask for it.
  `take_pair` takes a single sample and chooses the branch each time.
* **The sampled scan, the full scan and the bounds before both.** They are not copies: each proves
  a frame clean at a lower price than the next one. They share the scanner, the counts of a lane
  (`LaneCounts`) and the numbering of the lanes (`sampled_slot`).

### Flash counters

* **Counters in bits beside counters in numbers** (`counting_bs.rs` and `counting.rs`). 64 pixels
  share one block of bit planes with 6 bits a pixel and a ring of 64 frames. A counting window that
  does not fit into the ring needs the counters that keep the frame number of each run
  ([ADR 0401](adr/0401-all-six-band-persistent-batching-and-bit-sliced-counters.md)).
* **The short way through `close_edges_masks_with_slots_cur`.** Seven runs hold four even ones. In a
  window of less than three times the allowance, two of those four are always close enough, so only
  the odd ones are looked at. Most blocks end there. The long way also handles pauses.
* **Blocks named by the walker in `over_snapshot_at_frame_band`.** From four runs on, the walker
  over a batch already knows which blocks can hold a pixel over the limit. The snapshot then visits
  those, with the same code for each block.
* **`tiles_at_frames` with one level or with seven.** The usual case asks for one level. It is the
  same code with a type parameter, so that a block costs one word of sums and not seven.
* **`record_packed_direct1_block64_spill` beside `record_packed_direct1_block_bits_general`.** Both
  record the runs of one block. The first takes only full blocks of 64 pixels that have a spill
  buffer, so it needs no check of a length and its arguments fit into registers. The second takes
  shorter blocks, blocks in which every pixel has the same runs and turns the same way, and counters
  without a spill buffer.
* **`RunStrengths::record` beside `RunStrengths::record_band_bits`.** The first reads one direction
  per pixel and serves the pass that is not fused. The second reads the words of a fused pass, over a
  single frame or a batch.
* **`measured_at` beside the loops for one, two and more earlier frames.** It takes one pixel with
  its earlier frames. The bands of one luminance need no more than that, and the tests compare the
  loops with it.
* **Windows of more than 64 frames in `update_since_block_with_slots`.** The table of ring slots has
  64 entries. Longer windows look each frame up.

### Fine patterns under WCAG

* **The filters on words beside the general filter.** `flash/fine_strip.rs` loads 64 columns into a word
  and tests the 48 or 56 in the middle, so that each has its neighbours. It holds blocks of up to 8
  pixels and boxes of up to 16. Upright pictures of 1440 by 2560 pixels, pictures of 7680 by 4320 and a
  screen seen from very near need larger ones, and those go through the general filter.
* **A copy of the test for each common size.** `fine_strip::sized` compiles the same code again with
  the block and the box as constants. Every other size runs it with the two as values.

### Red-share certification

* **`compute_chg_opp_range_ycbcr8_aligned` beside `compute_chg_opp_range_general`.** The first
  compares the 8-bit samples of the file directly, 64 pixels of a row at a time, and turns only the
  pixels that changed into RGB. Other widths, 16-bit samples and RGB frames take the general way.
* **The way in tiles beside `turned_since` in the exact pass of Level 1.** Both decide which pixels
  made a transition since each origin frame. With 8-bit Y'CbCr frames of one layout, a width that is
  a multiple of 64 and at most 64 origins, the pass collects up to 512 pixels with their colours
  worked out once, compares them with one origin after the other, and drops an origin as soon as it
  has too many transitions. Every other source asks `turned_since` for one pixel and one origin at a
  time.
* **The table of u' and v' beside `red::is_far_pair_8`.** With BT.709 colours and a distance of 1/5
  a table and a few integers decide almost every pair of colours. The pairs too near the limit, and
  every other rule, take the exact comparison.

## Unsuccessful and rejected optimizations

During the single-standard (Ofcom) and all-six optimization passes against the 1080p 25 fps
feature-film benchmark (*Dominion*, 179,995 frames, ~2 h) and its stratified 1080p excerpt suites
(10-clip 3,796-frame suite, 4-slice 9-minute suite, and 20-slice 10-minute stratified suite) on the
Intel Core Ultra 9 285 (8 P-cores + 16 E-cores, 32 KiB E-core L1I/L1D, shared 4 MiB E-core L2
clusters, 36 MiB L3, baseline x86-64 SSE2), every candidate change was gated on 100% bit-exact JSON
and HTML parity plus hardware-counter or interleaved A-B-A benchmarks. The approaches below were
reverted, abandoned, skipped as neutral, or mathematically disproven. They are recorded here so
future work does not repeat dead ends unless the listed assumptions change.

### Decoding, fingerprinting and frame pipeline

* **Custom 4-way `u64` pixel fingerprint and synchronous `RandomState::hash_one` on the reader
  thread.**
  * *Tried:* Replaced stdlib SipHash-1-3 (`RandomState::hash_one`) replay fingerprinting with a
    custom 4-way keyed `u64` mixer; when code review rejected the custom hash for collision-strength
    risk, restored synchronous `RandomState::hash_one` directly on the reader thread.
  * *Measured outcome:* Synchronous `RandomState::hash_one` regressed every excerpt (`16.64 s` to
    `17.70 s` across the 10-clip Ofcom suite).
  * *Root cause:* Hashing ~6.2 MB/frame synchronously serialized the decoder/reader thread.
    Offloading stdlib `RandomState::hash_one` to a scoped worker thread recovered throughput
    (`17.10 s`) while keeping stdlib SipHash-1-3.
  * *Revisit criteria:* Only if a vetted, faster stdlib/crate keyed hash becomes acceptable under
    the replay-integrity contract.

* **Frame fingerprint in 4 or 8 states side by side instead of 2.**
  * *Tried:* Each step of a state waits for the step before it, so `fingerprint_frame` carried 4 or 8
    states with the same keyed step, to let the processor work on more of them at once.
  * *Measured outcome:* `big-buck-bunny-fast-cuts-1080p30.mp4` (242 frames) with all six rule sets and 4
    threads on six hosted runners of four types, 66 to 98 runs of each program on each: the whole check
    took -0.18% to +0.56% processor time with 4 states and -0.13% to +0.29% with 8. The two fingerprint
    threads took 0.33 to 0.57 ms a frame with 2 states, 0.45 to 0.59 ms with 4 and 0.29 to 0.60 ms with 8.
    With 8 they were faster on one runner of six.
  * *Root cause:* Not known. The machine code was not examined.
  * *Revisit criteria:* Only if the two fingerprint threads themselves get at least twice as fast inside a
    whole check.

* **Overlapping pre-decode `input_file` SHA3-256 with decoding.**
  * *Tried:* Moved input-file SHA3-256 hashing off the startup critical path by overlapping it with
    frame decoding.
  * *Measured outcome:* Rejected on specification review during the single-standard pass (later
    re-engineered only where startup contract allows).
  * *Root cause:* Violated ADR 0107's guarantee that the input digest is verified synchronously
    before decoding begins.
  * *Revisit criteria:* Done since #1009 in another way: the blocks of the file are still hashed before
    decoding begins, and only the fingerprint of the whole file is taken beside it
    ([ADR 0503](adr/0503-the-analysis-starts-beside-the-first-fingerprint.md)).

* **Frames that hold FFmpeg's own picture buffers instead of a copy.**
  * *Tried:* A frame of 8-bit H.264 video kept a reference to FFmpeg's buffers where the rows had no gap
    behind them and no parameter set of the stream allowed single fields. Every other picture was copied
    as before. Reports stayed the same.
  * *Measured outcome:* Decoding two film passages of 60 s and reading every sample took 8 to 9% less
    processor time, about 0.6 ms a picture. In a whole check with all six rule sets on 4 threads that shows
    only on a longer video, and not on every runner. `big-buck-bunny-fast-cuts-1080p30.mp4` (242 frames)
    took between -0.71% and +0.24% processor time on nine hosted runners. The same clip ten times in a row
    took -0.60%, -0.91%, -0.53% and -0.03% on four of them and -1.62% and +1.41% on two whose runs varied
    more. The median peak rose by 81 to 98 MiB on the clip and by 39 to 59 MiB on the long one, from about
    1.8 and 2.0 GiB. Cuts of 24 s of the film with 8 threads, 4 runs each, took 1.4% and 3.3% more, within
    the scatter of the runs, with a peak about 10 MiB lower.
  * *Second measurement:* With 24 threads, ten passages of the film took 0.69% less processor time
    (standard error 0.13) and 1.19% less elapsed time (0.27). On three of them, with the memory
    settings of version 1.0.0, the mean peak rose by 3.7%, 4.1% and 2.3%, to at most 3,794 MiB. The
    limit set before was 1% on average. Copying the few frames that outlive the first pass, so that
    FFmpeg can free its buffers, left it at 4.3%, 3.5% and 1.9%. Reports stayed the same.
  * *Root cause:* FFmpeg clears each new buffer. While frames hold its buffers it needs more of them, all
    in the first part of a video. On a short clip that costs what the copy cost. The higher peak is only
    partly understood: in one passage it falls while the video is still read, where FFmpeg's pool of
    buffers grows and doesn't shrink.
  * *Revisit criteria:* When the higher peak is acceptable or gone, as
    [issue 1200](https://github.com/martinfrancois/seizurecheck/issues/1200) says. It names the branch
    with the finished change. The change needs `unsafe` code that rests on what FFmpeg's H.264 decoder
    does with a picture after it returned it.

* **Excess FFmpeg decode threads (`decode_threads = 8`) and `BackgroundDrop` deferred deallocation.**
  * *Tried:* Raised FFmpeg decode threads from 4 to 8 on 24 cores and deferred `Analyzer` drop onto
    a background thread (`BackgroundDrop`) during report finalization.
  * *Measured outcome:* Contributed to ~34 active threads on 24 cores (`+248 core-s` pattern CPU,
    `+145 core-s` Phase 1 CPU, `+24.0 s` `join` on the full 1080p film); `BackgroundDrop` alongside a
    nearly full encrypted Btrfs volume saw finalization spike from `7.0 s` to `29.0 s`.
  * *Root cause:* Thread oversubscription preempted Rayon flash/pattern workers, and background
    `munmap` risked `mmap_lock` contention during HTML writing.
  * *Revisit criteria:* Keep `decode_threads <= 5` on 24 cores (never push total runnable threads
    past physical cores) and keep teardown synchronous unless `Analyzer::finish` drop itself exceeds
    `1 s`.

* **Counting the marked pictures of the HTML report side by side (tried in
  [#1053](https://github.com/martinfrancois/seizurecheck/issues/1053), not kept).**
  * *Tried:* The second count of [ADR 0511](adr/0511-the-report-marks-the-pixels-over-the-limit-from-a-second-count.md)
    takes one stretch of frames after the other, with all rule sets in one analysis. One trial counted
    up to three stretches at once, one gave each rule set an analysis of its own, one did both. Each
    analysis got as many threads as the whole check.
  * *Measured outcome:* Three passages of films with all six rule sets on 16 reserved threads, the
    median of two runs that took turns. The JSON and HTML reports were the same.

    | Whole run | 1080p, 824 frames, failures far apart | 1080p, 812 frames, failures close together | 1280 x 534, 227 frames, one stretch |
    | --- | ---: | ---: | ---: |
    | As it is | 6.57 s, 60 core-s | 11.50 s, 111 core-s | 4.18 s, 37 core-s |
    | Stretches at once | 5.74 s, 62 core-s | 11.38 s, 120 core-s | 4.13 s, 38 core-s |
    | Rule sets at once | 6.43 s, 63 core-s | 12.54 s, 143 core-s | 4.58 s, 49 core-s |
    | Both | 5.71 s, 64 core-s | 12.01 s, 144 core-s | 4.42 s, 49 core-s |

    The second count itself takes 2.0 to 4.7 s of these runs. It is limited to three failures of each
    rule set, so its cost doesn't grow with the length of the video. No whole film was measured.
    Stretches at once gained 0.83 s on one passage and at most 0.12 s on the others. They held at most
    2% more memory.
  * *Root cause:* Stretches that overlap are joined, so failures that lie close together leave one
    long stretch that takes most of the time. Within it WCAG 2.3.1 alone takes as long as all rule
    sets together, and the others repeat work that one analysis shares.
  * *Why not kept:* Only a short check whose failures lie far apart ends sooner. For that, each
    stretch would start its own threads and decoder, the memory estimate would have to cover up to
    three of them, and one that couldn't start would have to be counted again alone.
  * *Revisit criteria:* If the second count can read several frames in one batch as the first one
    does. Stretches at once are used since
    [ADR 0675](adr/0675-marked-pixels-are-counted-in-the-place-of-ended-replay-workers.md), but only where
    the replay had as many workers: their memory is free by then.

* **Counting the marked pixels beside the whole replay instead of after it.**
  * *Tried:* The second count of the frames before a failure started together with the replay of
    the patterns, on a thread, a decoder and an analysis of its own. Its result was used when the
    failures to mark were still the same at the end. It started only after the full parallel pass,
    with 8 threads or more.
  * *Measured outcome (2026-12-28, all six rule sets, both reports, the same reports everywhere):*
    * Two passages and the first 372 s of a feature film, 16 threads on 16 reserved processors,
      four pairs each: 42.9 to 38.1 s, 26.9 to 23.3 s and 75.4 to 73.0 s, without a higher peak.
      The processor time rose by 2.1%, and the limit fixed beforehand was 0.3%.
    * After that result further limits were fixed. Instructions with 8 threads, counted with
      Valgrind on two small made-up videos that started the early count: +0.01% and +0.06%, limit
      0.5%, met. Whole checks of four 1080p videos of 54 s with 8 threads on 4 processors, 24 pairs
      each. All four were made for this: a flashing area at the start, then a moving background with
      stripes over the whole picture at two places. Two of the backgrounds are clips of the
      [reference media](https://github.com/martinfrancois/seizurecheck-reference-media): 0.4% less
      time on the mean, limit 0.5% more, met. Peak RSS +7.7% on the mean, limit 1%, missed:

      | Background | Time | Peak RSS |
      | --- | ---: | ---: |
      | Striped groups | +0.8% | +26.4% |
      | Test pattern | -0.9% | -0.7% |
      | Clips `big-buck-bunny-fast-cuts-1080p30`, `bird-720p` and `fence-line-prairie` | -0.8% | +2.7% |
      | Clips `sintel-cave-dark`, `tears-of-steel-bridge-daylight` and `arctic-ice-graphics-50fps` | -0.8% | +2.2% |
    * With the first pass's flash counts finished before the replay and batches of two frames, the
      same limits were tried again on the four videos: 0.55% less time, met, and 1.75% more peak RSS
      on the mean (standard error 0.51%), missed. Striped groups had 5.0% more. In 3 of its 24 pairs
      the peak was 18% to 32% higher.
    * One check of a 580 s passage of that film on 24 threads took 9.4 s less with the early count
      than one without. About 4.6 s of it came from the count. The other part was in the first pass,
      which this change does not touch, so it was spread between two checks.
  * *Root cause:* The count holds the buffers of another analysis. When the first pass holds the
    most memory, that does not show. When the replay does, the count comes on top of the peak.
    Where the 2.1% of processor time come from is open. The instructions rule out work done twice,
    at least on the small videos. A lower clock and shared cores with more busy threads would fit,
    but that was not measured.
  * *Revisit criteria:* A count that holds much less, or a sure way to know before the replay that
    the count can't raise the peak. Waiting for the end of a worker is such a way for the last
    seconds of the replay, and is used
    ([ADR 0675](adr/0675-marked-pixels-are-counted-in-the-place-of-ended-replay-workers.md)).

* **Copying a decoded plane with one call when its rows have no gaps.**
  * *Tried:* On 2027-01-01 `Plan::plane_u8` copied a whole plane at once where FFmpeg's rows follow each other, into a
    buffer that was not cleared before.
  * *Measured outcome:* 123.5 µs instead of 119.1 µs for a 1080p picture in 4:2:0. With gaps between the rows there
    was no difference.
  * *Root cause:* Copying row by row already runs at the speed of the memory, about 52 GB/s, and clearing a vector
    costs nothing.
  * *Revisit criteria:* Only without any copy, when a frame can keep FFmpeg's own buffer.

* **Fewer page faults and large fills between the decoded picture and the luminance.**
  * *Tried:* Nothing was changed. Counted what causes the page faults of a whole check of a 60-second 1080p passage of
    *Dominion* (1,508 frames, all six rule sets, both reports, `--threads 4 --memory 5GB`): `perf record -e
    page-faults:u -c 32 -m 16 --user-callchains --call-graph dwarf`, and the callers of `memset`, `memcpy` and
    `memmove` of 32 KiB or more with a preloaded counter.
  * *Measured outcome:* 600,000 to 650,000 page faults a check, about 420 a frame (1.7 MB), with `1.8 s` of system
    time beside `95.3 s` of user time. By the code that touches the fresh page: `45%` libc's `memset` (of all faults
    `7.3%` for `vec![HeadSlot; n]` in `flash::counting::Counter`, `4.6%` and `3.3%` for FFmpeg's `av_buffer_allocz`
    and `av_refstruct_alloc_ext_c`, `4.0%` for `vec![Run; n]` in `Counter::materialize_from_bs_in`, `2.7%` for
    `flash::detection::ExtremaVec::resize`, `2.0%` for `sparse_presence` of the pattern pre-scan), `17%` the luminance
    strip where it writes a new 16-bit plane, `15%` libc's `memmove` (`5.6%` for `Plan::plane_u8`, `3.4%` for vectors
    that grow), `3.5%` mimalloc. Fills of 32 KiB or more add up to 2,762 MB in 16,707 calls a check and copies to
    1,325 MB in 8,266 calls. The largest are the copies of `Option<Direction>` planes in `SynchronyGate` (805 MB),
    mimalloc's zeroing (646 MB), `Vec<u32>::resize` in `SynchronyGate` (466 MB), FFmpeg (390 MB), `Counter` (350 MB)
    and `ExactRedBits::recycle` (230 MB). FFmpeg's are the decoder's own buffers. None of the others is in the copy of
    the decoded planes, the conversion or the photometry.
  * *Root cause:* The pools of planes work. The faults of the luminance strip are as many as about 100 new 16-bit
    planes, of the 3,000 that a check writes. The planes of the decoder and of the luminance that still fault are the
    ones that a pool makes new after it was trimmed to keep the peak of memory low. They are `23%` of the faults,
    which is `0.4%` of the time of the check at 4 threads.
  * *Revisit criteria:* System time above `3%` of a whole film at 24 threads. Then start with the fills and copies of
    whole planes for each batch in `flash/counting.rs`, `flash/admission.rs`, `flash/detection.rs` and
    `analysis/lazy_red_share.rs`.

* **Frame fingerprint mixed row by row inside the copy of the decoded picture.**
  * *Tried:* On 2027-01-02, by a temporary switch: the fingerprint threads return nothing, and the copy of each plane
    runs the same two chains of keyed steps over every row right after copying it, which is what a fingerprint carried
    by the frame would cost. Controls: no fingerprint, and the fingerprint on the reader thread after the copy. Two
    one-minute passages of a 1080p feature film, all six rule sets, 16 threads on 16 processors, whole check, two
    rounds.
  * *Measured outcome:* Reports identical in all 16 runs. Cycles against the program as it is, mean of the rounds: in
    the copy -0.4% and -1.2%, on the reader after the copy -1.1% and -0.1%, no fingerprint at all -2.4% and -1.8%.
    First pass with the mix in the copy: +4.2% and +0.8%. Two runs of one form differ by 1 to 3%.
  * *Root cause:* The fingerprint is 0.7 to 0.9% of the processor time, and half of that is the multiplications
    themselves: 2 million cycles a frame even when the picture is in the first-level cache, because each step waits
    for the one before. Only the waiting for memory moves into the copy (0.3 to 0.45% of the check), and the reader
    thread then takes 0.9 ms a frame instead of 0.45 ms.
  * *Revisit criteria:* A mix with at most a quarter of today's work, or a profile of a film in which the fingerprint
    takes more than 2% of the processor time.

### Y'CbCr conversion and photometry

* **Fused Y'CbCr 4:2:0 to RGB, change/single-channel masks, and dual photometry kernels.**
  * *Tried:* Four iterations fusing 4:2:0 Y'CbCr unpacking directly with diff masks and dual
    photometry: per-pixel branchless 4:2:0 fusion, a monolithic 2-row `measure_ycbcr8_420_2rows_dual_own_8`
    kernel, a 16×2 planar `prev_r/g/b` + `max_y_by_cr` fused pass, and a 2×64 L1D-tiled planar
    `PACKUSWB` pass re-interleaving into `now_code`.
  * *Measured outcome:* Regressed across every iteration: `+21.5 s` CPU (`37.84 s` to `40.19 s` on
    the 10-clip all-six suite; kernel alone took `13.4%` E-core / `10.8%` P-core), `+1.3%` cycles on
    motion excerpts (`3.54%` vs `2.78%` combined), and `+0.7%` to `+7.9%` cycles with E-core IPC
    drops (`2.78` to `2.66`).
  * *Root cause:* Register spills, E-core 32 KiB L1I overflow, unpredictable per-pixel branches on
    H.264 grain, duplicate writeback traffic whenever downstream code still required interleaved
    `[[u8; 3]]`, and moving block min/max out of 4-wide SSE2 into scalar `cmp+cmov` chains.
  * *Revisit criteria:* Only if every downstream consumer (`photometry`, `flash::red`, masks) natively
    reads planar `(r, g, b)` tile planes with zero re-interleaving, branches are const-specialized,
    and block min/max stays in 4-wide SSE2.

* **Zero-LUT 8-wide baseline-SSE2 integer chroma offsets in `conversion.rs`.**
  * *Tried:* Replaced the 256-entry `i16` chroma offset LUTs (`cb_b`, `cb_g`, `cr_r`, `cr_g`) with
    8-wide SSE2 integer multiply-shift arithmetic (`pmulhw`/`pmullw`/`pmaddwd`), plus `si == 0`
    toward-mask skipping.
  * *Measured outcome:* Regressed RGB conversion CPU by `+61%` on the 20-slice stratified 1080p
    benchmark (`30.9` to `49.7 core-s`, ~`+225 core-s` projected on the full film).
  * *Root cause:* Baseline SSE2 lacks SSSE3 `pmaddubsw` and 256-bit widens; emulating exact 24-bit
    chroma coefficients executed far more instructions and spills than L1D-hot 512-byte LUT gathers.
  * *Revisit criteria:* Only on targets with AVX2/AVX-512, or test `si == 0` toward-mask skipping in
    strict isolation without removing the LUTs.

* **`sc_max_gb` doomed-leg pruning inside `convert_row16` and scalar sub-block `changed_masks`.**
  * *Tried:* Added per-pixel `sc_max_gb` comparisons inside `convert_row16`, and separately tried a
    scalar sub-block loop for `changed_masks`.
  * *Measured outcome:* `sc_max_gb` regressed RGB conversion by `+10.3%` to `+14.6%` across 1080p
    excerpts; scalar `changed_masks` regressed Phase 1 by `+51 ms` on a single 15 s clip.
  * *Root cause:* Unconditional per-pixel work inside the 16-pixel conversion loop penalized every
    changed pixel more than downstream single-channel pruning saved; scalar masking lost SSE2
    vectorization.
  * *Revisit criteria:* Keep `convert_row16` and `changed_masks` strictly vectorized without
    detector-specific per-pixel branches.

* **Fusing block min/max and `to_q` quantization into the photometry weighted-sum loop (or using
  scalar min/max).**
  * *Tried:* Replaced the separate vectorized `update_block_minmax_and_quantize_16` pass with scalar
    min/max or a fused 4-wide/16-wide weighted-sum + min/max + quantization loop, and separately
    tried fusing `cur_step`/`prev_step` abs-diff + `sub_blk` + `red_gate_16` into dual photometry.
  * *Measured outcome:* Regressed `p1_photo` by `+23.8%` to `+42.4%` (`+9.9 core-s` on the 1080p
    mini-suite) for fused `minmax + to_q`, `+26.0%` (`+10.1 core-s`) for fused 4-wide `DualWeight`,
    and `+17%` to `+19%` for fused `cur_step`/`sub_blk`.
  * *Root cause:* The 128-byte `la16`/`lb16` stack buffers are 100% L1D-resident (2 cache lines);
    keeping `update_block_minmax_and_quantize_16` as a pure loop lets LLVM auto-vectorize both loops
    without register spills, whereas fusing broke SSE2 vectorization and exceeded E-core register/L1I
    budgets.
  * *Revisit criteria:* Never break the separate vectorized `update_block_minmax_and_quantize_16`
    pass unless disassembly verifies straight-line spill-free SSE2 codegen.
  * *Since then:* Done with named instructions, which leave the compiler no choice, see
    [The luminance of two models with named instructions](#the-luminance-of-two-models-with-named-instructions).

* **Outlining `update_cutoffs_64_from_blocks` and upfront `as_chunks::<64>()` in `photometry.rs`.**
  * *Tried:* Outlined `update_cutoffs_64_from_blocks` (shrinking `measure_strip_dual_own_8_bits_inner_soa`
    from `44.1 KiB` to `25.6 KiB`) and added upfront `as_chunks::<64>()` slice proofs.
  * *Measured outcome:* Regressed `photo` by `+2.03%` (`+2.24 core-s`, `4.6×` measurement drift) on
    the 20-slice stratified 1080p benchmark.
  * *Root cause:* Perturbed LLVM's register allocation and loop codegen inside the hot dual-photometry
    inner loop.
  * *Revisit criteria:* Test codegen refactors one function at a time with warmed A-B-A gating.

* **Emitting a pre-quantized 4 MiB `lum_q` plane, `TileRedSummary`, or `block_max_rgb` in Phase 1.**
  * *Tried:* Emitted pooled `lum_q: Arc<Vec<i16>>` (`4 MiB`/plane) in Phase 1, unconditional `16×16`
    `TileRedSummary` RGB bounding boxes, or `8 KiB` per-frame `block_max_rgb` dark-group exports.
  * *Measured outcome:* `lum_q` regressed Phase 1 by `+38 core-s` (`photo +25%`), bloated RSS by
    `+500–600 MiB`, and gave `0.0%` speedup in `compact_planes` (strided ramp walks still fetched one
    64-byte cache line per step regardless of 2 B vs 4 B pixels). `TileRedSummary` added
    `+5.6 core-s` to Phase 1 while saving only `~100 ms` in lazy-red certification. `block_max_rgb`
    regressed total mini-suite CPU by `+27.4 core-s`.
  * *Root cause:* Adding `1.72 MiB`/band pushed Phase 1 working sets from `3.44 MiB` to `5.16 MiB`,
    crossing the 4 MiB E-core shared L2 cliff; single bright highlights invalidated 1,920-px lines
    and mixed-brightness tiles defeated RGB-box pruning.
  * *Revisit criteria:* Do not add extra per-frame output planes in Phase 1 while per-band working
    sets sit near the 4 MiB shared L2 limit (revisit only if primary luminance planes shrink from
    `u32` to `u16`).

* **The colour offsets of 16 pixels at once with named instructions.**
  * *Tried:* On x86-64, added up two table entries of 16 bytes, one for Cb and one for Cr, for the red, green
    and blue offset of a chroma pair, and spread the offsets of 8 pairs over 16 pixels with the crate `wide`
    ([ADR 0681](adr/0681-explicit-vector-instructions-come-from-the-crate-wide.md)), in place of single 16-bit
    stores.
  * *Measured outcome:* The inner loop of the conversion took 83 to 85% of its time in a small program that
    named its instructions with the crate `safe_arch`. The whole check, against the same program without the
    change, did not get faster: +0.33% ± 0.25 processor time on ten one-minute passages of a feature film in HD
    (four runs of each program for each passage, 16 reserved processors, in the small parallel pass because of
    `--memory 14GB`). On GitHub's Linux runners, as in the entry on short turns below, the mean of five public
    clips was 0.00% (-0.08% to +0.10%). A sixth clip, at 60 frames per second, never runs this loop and still
    changed by -0.95% ± 0.32 (12 pairs). The reports were the same. The trial also failed the exact test of its
    table for the FCC matrix by one unit of green, which was not followed up.
  * *Root cause:* Not proven. The conversion is about 2% of the processor time on the film, so even the gain of
    the small program would be about 0.3%, no more than two builds can differ by.
  * *Revisit criteria:* Only together with a change that takes work out of the steps around the conversion.

* **32 pixels at a time in the conversion to RGB, with AVX2.**
  * *Tried:* On 2027-01-01 the inner loop of `rgb_soa_and_masks_band_8_ycbcr_diff_inner` and `rgb_band_into_8_soa`
    took 32 pixels instead of 16, in a trial build that chose AVX2 while it ran.
  * *Measured outcome:* The pan of `film_speed` took 5.2% longer and the first pass of Ofcom 4.3% longer. With 16
    pixels the same two took 2.5% and 1.1% less time than before.
  * *Root cause:* The loop skips pixels that did not change, and a step of 32 skips less often. Three channels of 32
    pixels also need more than the 16 vector registers.
  * *Revisit criteria:* With AVX-512, or when the chroma tables are replaced by arithmetic.

* **Quick ways out of the luminance measurement: a red test first, and single pixels where few changed.**
  * *Tried:* On 2027-01-01, two trial builds. One asked whether any of 16 pixels has enough red before it looked for
    candidates of the red check. The other measured single pixels where 4 or fewer of 16 had changed.
  * *Measured outcome:* The red test made the first pass of Ofcom 4.3% slower. The single pixels cost 0.1 to 2.5% more
    processor time on three one-minute passages of the 1080p *Dominion* and 4.0% on a 180-second one.
  * *Root cause:* About 90% of the lit pixels that are not red have enough red for the first test. Whether few pixels
    changed alternates irregularly in real video, so the branch is often guessed wrong.
  * *Revisit criteria:* Only for whole blocks of 64 pixels, or for recordings of a screen.

* **The minimum and maximum of a strip in a pass of its own.**
  * *Tried:* On 2027-01-01 `measure_strip_own_8_with_blocks` was split into one pass for the luminance and one or two
    for the lowest and highest value of each block, each with AVX2.
  * *Measured outcome:* 33% more time in this function on a one-minute passage of the 1080p *Dominion* (1.34 s instead
    of 1.01 s).
  * *Root cause:* The strip goes through the registers two or three times instead of once.
  * *Revisit criteria:* Only as one pass that does everything.

* **Other forms of the AVX2 kernel for the luminance of 16 pixels under two photometers.**
  * *Tried:* Six other forms of `measure_16` in `photometry/avx2.rs`, in a timing program outside the repository (240
    groups of 16 random pixels, 20,000 passes, `perf stat` in user space, on E-cores of the Core Ultra 9 285). The
    codes read as bytes from memory instead of out of a register. The sums in general registers. Tables with the
    weights moved up by 16 bits, so that the luminance is the high half of each 64-bit sum and two `shufps` for each
    four pixels take it out without shifts, blends and inserts, once with 128-bit and once with 256-bit operations
    after the sums. The place of a table entry taken out of the register by one shift and one mask. The same with a
    rotate of the register, which needs no copy first.
  * *Measured outcome:* Instructions and cycles for 16 pixels, with the loop of the timing program in them: the plain
    loop over pixels `526` and `91`, the kernel of the repository `299` and `46.6`, bytes from memory `235` and
    `47.0`, sums in general registers `235` and `46.5`. In a second build with the kernels not inlined: the kernel
    `326` and `48.4`, the place by shift and mask `337` and `45.7`, the same with a rotate `325` and `44.3`, the moved
    tables with 128-bit or 256-bit operations within the noise of the kernel. Every form gave the same planes and
    ranges as the plain loop. The best form is `8%` below the kernel in cycles, about `0.3%` of a whole check, so none
    went into the program.
  * *Root cause:* An E-core runs `7.3` to `7.4` instructions a cycle in every form, and every form keeps about 300
    instructions. Bytes from memory save 64 instructions but need six reads of memory a pixel in place of three, and
    the cycles stay the same (why was not examined further). A table entry has 16 bytes and an x86 address scales by 8
    at most, so each of the 48 table places of 16 pixels costs a copy, a shift and a mask. The compiler turns a rotate
    back into these three.
  * *Revisit criteria:* A way to get the place of a table entry in two simple instructions without a read of memory
    (about 250 instructions for 16 pixels), or a strip that has to give less: one photometer at a time, or no 32-bit
    planes.

* **The place of a table entry from a vector instead of from a register, in the AVX2 kernel for the luminance.**
  * *Tried:* On 2027-01-02, in a timing program outside the repository (240 groups of 16 random pixels, 20,000 passes,
    `perf stat` in user space, on E-cores of the Core Ultra 9 285). The kernel takes eight codes as one 64-bit number
    and cuts each out with a shift and a mask. Tried instead: four codes in a 32-bit number, and the codes widened in
    a vector to 16-bit fields that already hold the code times 16 (`vpmovzxbw`, `vpsllw`), taken out of the vector as
    64-bit pieces, as 32-bit pieces or one 16-bit piece for each place.
  * *Measured outcome:* Instructions and cycles for 16 pixels: the kernel 338 and 54.8 to 55.7, 32-bit numbers 335 and
    54.0, fields from 64-bit pieces 289 and 64.3 to 65.2 (313 and 64.2 as safe code can index the table), from 32-bit
    pieces 257 and 66.0, from 16-bit pieces 293 and 76.6. Fewer instructions, 17% to 40% more cycles. Every form gave
    the same planes and ranges.
  * *Root cause:* A move from a vector to a general register costs an E-core more than the three instructions it
    saves: the forms with fields run 3.8 to 4.9 instructions a cycle where the form with a register runs 6.2. The
    place of a table entry is bound by the reads and by those moves, not by the number of instructions.
  * *Revisit criteria:* A processor family whose gathers beat 48 scalar reads of 16-byte entries, in a build that may
    use them.

### Flash detection and bit-sliced counting

* **16-bit quantized interval SoA `(skip_lo, skip_hi)` + 16-pixel block envelopes in `flash::detection`.**
  * *Tried:* Added 4 B/px `(skip_lo, skip_hi)` + `(blk_lo, blk_hi)` envelope arrays (`~16 MiB`/frame
    across 2 detectors) and a 3-level `lum_changed` -> envelope -> candidate filter.
  * *Measured outcome:* Regressed total cycles by `+5.95%` to `+7.43%` (`+20B` to `+40B` cycles,
    `+348M` to `+955M` branch misses); `detect_turns_and_joint_bits` jumped `3.8% -> 8.21%` and
    `detect_short_turns_bits` jumped `2.4% -> 7.21%`.
  * *Root cause:* Most video pixels are in `DIR_NONE` or hovering at their active extremum, where
    `(skip_lo, skip_hi)` is empty (`skip_lo >= skip_hi`), so the envelope almost never skipped while
    adding `~30 KiB`/tile of L1/L2 pressure and heavy branch mispredictions.
  * *Revisit criteria:* Only with an in-place zero-extra-state SIMD filter, or restricted strictly
    to blocks already known to contain wide-gap `DIR_RISING`/`DIR_FALLING` pixels.

* **In-place `DIR_NONE` min/max absorption inside the 8-pixel SSE2 `turn_mask_*` loop.**
  * *Tried:* Unpacked 8-pixel `(lo_i32, hi_i32)` branches and emulated 32-bit `min`/`max` inside the
    8-pixel baseline-SSE2 loop to absorb non-transitioning `DIR_NONE` drift in place.
  * *Measured outcome:* Regressed cycles by `+1.1%` to `+2.0%` (`+32.8B` to `+58.6B` instructions;
    `detect_short_turns_bits` `3.31% -> 5.88%`); moving `DIR_NONE` handling out of the vector loop
    immediately recovered `-1.93%` cycles on motion excerpts.
  * *Root cause:* Once a pixel has a single 20 cd/m² excursion it never re-enters `DIR_NONE`; >95%
    of steady-state blocks are mixed/directed and paid ~22 wasted baseline-SSE2 emulation
    instructions (no SSE4.1 `PMINSD`/`PMAXSD`) per 8 pixels.
  * *Revisit criteria:* Only if `SSE4.1+` is enabled or gated behind a per-block `any_none` bitset
    so steady-state blocks pay zero instructions.

* **Auxiliary per-pixel/per-block detection bitmasks (`other_q`, `none_mask`, `dir_bits`,
  `cur_step`, `ALL_ZERO_FALLING`, 3-slot `tile_blocks_ring`).**
  * *Tried:* Multiple attempts to pre-filter `flash::detection` using a 4 MiB/detector `other_q`
    plane, separate `none_mask`/`dir_bits` bitmaps, eager `joint_cand_q64`, `cur_step + prev_step`
    thresholds, `ALL_ZERO_FALLING` flags, or a 3-slot `tile_blocks_ring` computing per-block
    `short_possible`/`joint_possible`/`below_cutoff` masks.
  * *Measured outcome:* Every variant regressed `p1_det`: `+5.6%` to `+16.0%` (`other_q` + split
    bitmaps), `+9%` to `+17%` (`cur_step`/`none_mask`), `+4.2%` (`other_q` + `ALL_ZERO_FALLING`),
    and `+5.29%` (`+9.74 core-s` on the 20-slice benchmark, plus parity mismatch, for
    `tile_blocks_ring`).
  * *Root cause:* Bloated the 4 MiB shared E-core L2 working set, split single-stream `active_q`
    loads into multiple streams, and added per-block branch/dispatch overhead exceeding the rare
    cold `older` / `other` loads saved.
  * *Revisit criteria:* Do not add extra multi-MiB per-pixel planes or per-block pre-pass bitmasks
    around the inlined SSE2 `p1_det` inner loop.

* **Outlined 4-wide continuation peeler, single-mask `any_hit` split-on-hit, `+1`-biased
  `DIR_RISING`, and inlined `nz_blocks` accumulators in `flash::detection`.**
  * *Tried:* (a) `#[inline(never)]` 4-wide `[i32; 4]` continuation/zero-diff peelers; (b) replacing
    branchless 3-flag-array SSE2 packing with `any_hit` + scalar split-on-hit + `rev_mask`
    pre-filter; (c) `+1`-biasing `DIR_RISING` in `pack_active_q` + `origin != old` + inline
    `joint_prev_older`; (d) accumulating 6 live `nz_*`/`tcut_differs` `u64` masks inside the hot
    block loop.
  * *Measured outcome:* (a) `+1.9%` to `+18.0%` `p1_det` regression (plus parity mismatch); (b)
    `+47.2%` `p1_det` regression (`+40.2 core-s`, `+2.72%` wall); (c) `+3.28%` `det` / `+1.02%`
    `cnt` regression (skipping `(a == 0, v_q == 0)` was also mathematically unsound for
    return-to-extreme `v == lo == 0`); (d) `+1.72%` `det` regression (`+3.77 core-s`, `18×` drift)
    from GPR spills.
  * *Root cause:* The straight-line branchless SSE2 `pcmpgtw`/`pmovmskb` kernel + sparse scalar
    loop is strictly register- and branch-sensitive; adding scalar split-on-hit, out-of-line quarter
    scans, or 6 extra live GPRs breaks auto-vectorization or causes stack spills.
  * *Revisit criteria:* Keep `turn_mask_*_q16_split` strictly branchless and register-lean; verify
    any `detection.rs` change individually with disassembly and A-B-A gating.

* **Scalar `HeadSlot` counting tweaks (1-slot caching, >2 extra live locals, inlining 14-variable
  twin loops, minimum-tracking coarse cache, raised `shift_block` dense threshold, inline
  `HistDelta`, inline `over_snaps`, scalar 6-branch `over_snapshot_tile`, single-threaded
  `unpack_into`).**
  * *Tried:* Multiple micro-optimizations on the pre-bit-sliced scalar counter: caching the last
    pixel's `(head, last, spill)`, adding >2 live locals or inlining a 14-variable twin loop across
    call sites, tracking minimum run frames in a coarse cache, raising `shift_block`'s dense
    threshold, inline fixed-size `HistDelta` and `[Option<BatchOverSnap>; 12]` (`+3.1 KiB`/band-frame),
    a scalar 6-branch `over_snapshot_tile`, and single-threaded `unpack_into`.
  * *Measured outcome:* 1-slot caching regressed `+2.7%` total cycles (`+15.9 core-s` on one 15 s
    clip); twin-loop inlining added `+10%` CPU; inline `HistDelta` regressed 10-clip Ofcom wall to
    `18.71 s`; `over_snaps` + scalar `over_snapshot_tile` + single-threaded `unpack_into` regressed
    10-clip all-six wall `43.78 s -> 46.06 s` (`+94 ms` in `p2_merge`, `+8–10%` CPU, `p2_admit` up
    to `2.84 s`).
  * *Root cause:* x86-64's 16 GPRs cannot hold extra live locals in scalar counter loops; natural
    live-action pixels rarely share adjacent state; struct bloat hurt cache traffic.
  * *Revisit criteria:* Largely superseded by 64-pixel bit-sliced `BitSlicedBand`; never add extra
    live GPRs or multi-KiB inline optional arrays to per-band frame outputs.

* **Adding up the changes of a cell column by column in `flash::moving_count`.**
  * *Tried:* Added 8 rows of `Option<Direction>` into one count per column, then summed each cell, in the
    hope that the compiler works on 16 pixels at a time.
  * *Measured outcome:* `+1.7%` to `+3.3%` processor time at 30 fps on 4 threads
    (`1,725M -> 2,360M` instructions for the cells in the first 3 s of the fast cuts clip, Ofcom).
  * *Root cause:* The compiler does not vectorise a comparison of `Option<Direction>` values. It took 8.7
    instructions per pixel even where nothing changed.
  * *Revisit criteria:* None. Mapping 8 values to the bytes they are stored as gives one load, and the
    count takes 0.8 to 2.6 instructions per pixel.

* **Deferring `over_snapshot` (`lazy_over_bpos = true`) for already-exceeding Ofcom/NHK counters.**
  * *Tried:* Skipped L2-hot Phase 1 `over_snapshot_tile` and deferred snapshots to Phase 2 even when
    a counter was already exceeding at batch start.
  * *Measured outcome:* Pushed `all6` snapshot cost from `499 ms` to `1,174 ms` on a flash-heavy
    15 s clip, driving a `38.37 s -> 40.56 s` regression on the 10-clip all-six suite.
  * *Root cause:* Already-exceeding counters almost always remain exceeding throughout the batch, so
    deferring forced cold band re-reads outside the L2-resident 2-row tile loop.
  * *Revisit criteria:* Re-measure only if bit-sliced band snapshots fit completely in 30 KiB L1D
    and Phase 1 tile residency no longer matters.

* **Branchy sparse/zero-guarded `BitSlicedBand` updates, register-only `close_edges_masks`,
  monomorphized Harley-Seal `Csa16`/`Csa8` + 64-block chunk-major `start_ring`, sparse
  `PackedLumBits`, carry-lookahead `ge_u6_masks`, and 64-byte `BitSlicedCore` side tables.**
  * *Tried:* (a) `<= 3`-bit / `{0,1}` / per-level `if m != 0` guards in `accum_level_deltas` and
    `inc_u6`/`dec_u6`; (b) 6-bit register timestamps `last_p0`/`last_p1` (`ge_u6`/`set_const_u6`)
    replacing `[u64; 64]` stack histograms in `close_edges_masks`; (c) `+2,178` LOC of monomorphized
    `Csa16`/`Csa8` accumulators + 512-byte power-of-two chunk-major `start_ring` + batch
    re-attachment; (d) `PackedLumBits::Sparse` (`bs_cnt_ge_mask` scan) + `tile_tier_had_over` +
    software-`count_ones`-gated `abs_diff_ge_mask_64` + 21-op carry-lookahead `ge_u6_masks`; (e)
    shrinking `BitSlicedCore` `128 B -> 64 B` via lazy `cont_tr_off` / `PauseBlock` side tables.
  * *Measured outcome:* (a) `+422M` branch misses (`+13.4B` cycles) on a flash-heavy excerpt; (b)
    `close_edges_masks` flat (`1.54% -> 1.53%`) with `+16.3B` instructions; (c) `+4.8%` normalized
    `p1_cnt` regression; (d) `+3.5%` to `+9.6%` `cnt/det` regression; (e) `+0.81%` `cnt` and
    `+3.26%` Phase 1 wall regression.
  * *Root cause:* On Arrow Lake, a 16–20 cycle branch misprediction costs 3× more than a branchless
    4–6 cycle SWAR popcount or 7-step L1D OR loop (at 25 fps, `ef = 8`); large monomorphized CSA
    arrays overflowed 32 KiB E-core L1I; exact 512-byte power-of-two `start_ring` strides induced
    32 KiB L1D set-associativity conflicts; baseline x86-64 lacks `POPCNT`; and side-table
    indirection outweighed shrinking `BitSlicedCore` from 128 B to 64 B.
  * *Revisit criteria:* Keep bit-sliced inner loops branchless and compact (L1I-safe), avoid
    power-of-two `start_ring` strides, and revisit register `close_edges_masks` only at `>= 50–60 fps`
    where `ef` doubles.

* **Cross-predicate luminance counter twinning (`C7 <- {C13, C9, C14}` flat, `C7 <- {C13, C9 <- C14}`
  2-level, and `C0` WCAG onto `C7`).**
  * *Tried:* Twinning ITU-R/NHK/WCAG luminance counters onto `C7` in a flat 1-level tree, in a
    zero-cliff 2-level hierarchical tree (`+3,890` LOC), and twinning standalone WCAG `C0` onto `C7`.
  * *Measured outcome:* Flat 1-level tree regressed `p1_cnt` by `+9.3%` normalized; 2-level tree
    produced zero gain (`+0.12%` `cnt` on the 20-slice benchmark, within `0.11 core-s` drift); `C0`
    twinning was rejected before implementation.
  * *Root cause:* Flat twinning broke `C9 <- C14` sharing on the first >66 ms gradual ramp. The
    2-level tree empirically proved that `C9` (WCAG 10% relative contrast) and `C7` (ITU-R 20 cd/m²
    absolute contrast) diverge on nearly 100% of dark/midtone blocks in real footage, immediately
    falling back to two separate 1-level pairs. Twinning `C0` would break `p1b(N) || p1(N+1)`
    concurrency and cannot rewind `C7` on mid-batch `FinePatternFilter` drops.
  * *Revisit criteria:* Only twin counters whose detection predicates agree on >90% of real-video
    blocks (e.g., identical threshold differing only above `160 cd/m²`).

* **Pass-2 deferral for luminance flash detectors.**
  * *Tried:* Analyzed applying `LazyRedShare`-style Pass-2 deferral to luminance flash counters.
  * *Measured outcome:* Empirically ruled out before implementation.
  * *Root cause:* Bit-exact JSON requires exact `transition_counts` down to `count >= 1`; on the
    1080p feature film, active luminance `transition_counts` cover `80.1%` of frames for Ofcom/ISO,
    `78.1%` for ITU-R/NHK, and `95.2%` for WCAG, leaving no sparse regime to defer.
  * *Revisit criteria:* Only if a non-default mode ever omits non-failing `transition_counts`.

* **Paths for 16 pixels at once where many of them change (`filter_dense_directed_*`, shipped in 0.5.0 and
  removed after 0.7.0).**
  * *Tried:* Where at least 3 of 16 pixels were back at their extreme or possibly reversed, or at least 5
    went on in their direction, `flash::detection` handled all 16 in a branch-free loop that the
    compiler turns into SSE2, before the pixel-by-pixel loop. One build compared the thresholds 3 and 5 (as
    shipped), 16 and 16 (only when all change), and 17 (never).
  * *Measured outcome:* On two one-minute 1080p passages of *Dominion* (24 threads, all six), never taking
    them cut the detection from 25.3 to 22.8 and from 21.1 to 18.2 core-s. On four made clips in which
    nearly every pixel changes (8 s each, three runs each through the program), the whole check took 0.8%
    less on noise, 0.8% less on a brightness wave, 2.5% less on black and white flashes and 0.7% more on red
    flashes, all within the spread between runs. The detection alone took 12%, 15% and 17% less on noise and
    the two kinds of flashes, and 5% (0.1 core-s) more on the wave. The reports were the same.
  * *Not covered:* `analysis_speed` checks frame by frame and doesn't contain the batch detectors, so its
    noise and flashing pictures say nothing here. Rule sets on their own were not timed.
  * *Root cause:* Not proven. The likely reason: such a group reads up to five values for each of its 16
    pixels and packs up to five flags, even if only three pixels needed it, and pixels that really reversed
    go through the loop afterwards anyway.
  * *Revisit criteria:* When a level with 256-bit vectors becomes the baseline, or for content where nearly
    every pixel turns in every frame and the detection leads the profile.

* **One shared read of the starts for all flash maps that share a counter.**
  * *Tried:* On top of [#1079](https://github.com/martinfrancois/seizurecheck/pull/1079), read the starts
    once for all maps that share a counter, together with a table for the places of the blocks
    ([#1082](https://github.com/martinfrancois/seizurecheck/issues/1082)).
  * *Measured outcome:* No gain that stands out from the spread, on two passages of a feature film in HD
    (818 and 542 frames), all six rule sets, both reports, 24 threads on 8 reserved processors. #1079
    took 95.4% and 98.0% of the processor time of version 0.7.0, and with this change 95.6% and 98.4%
    (medians of four pairs). Together with the change of the next entry it took 99.9% and 100.5% of
    #1079 (medians of six pairs, single pairs 88.6% to 112.1%). A gain below about 1% could be hidden.
    For 77 frames Callgrind counted 0.30 thousand million instructions for the maps, against 0.29 before.
    The maps were about 0.5% of all instructions here, and 2.4% of the processor time over ten one-minute
    passages. Timed alone, the table took 4 to 7 ns a block instead of 24.
  * *Root cause:* The two parts were judged together, by whole runs and by instructions, and the table was
    only to come back with fewer instructions. The likely reason that neither showed the gain is that the
    table saves divisions, which are few instructions but slow ones. Samples of the function in a whole
    check showed later that it saves time, so the table is back: [The cells of the flash maps from a
    table](#the-cells-of-the-flash-maps-from-a-table). The shared read has no measured gain of its own.
  * *Revisit criteria:* Only if samples show the read of the starts, not the adding, as a cost of the maps.

* **A function of its own for the loop that joins three colour planes into pixels.**
  * *Tried:* The Callgrind totals of two programs differed by about 1 thousand million instructions, and
    the loop `dst[i] = [now_r[i], now_g[i], now_b[i]]`, which keeps the last frames of a batch, seemed to
    be the cause. Moved it out of the large closure around it, on top of #1079.
  * *Measured outcome:* 100.4% and 100.3% of the processor time of #1079 on the same two passages (single
    pairs 90.5% to 110.4%).
  * *Root cause:* The loop did not cause the difference. With several threads the frames are grouped
    differently from run to run, and one and the same program counted 53.5 to 55.1 thousand million.
    Compare single functions, or totals of runs with one thread.
  * *Revisit criteria:* Only with a different layout of the kept frames that needs no such loop. They have
    one now: [The last frames of a batch in planes](#the-last-frames-of-a-batch-in-planes).

* **Adding up the strong cells of moving flashes only when a moving part was found.**
  * *Tried:* Not built. The cells of the strong transitions are read only in frames where a flash that moves
    was found, but a batch adds them up in every frame.
  * *Measured outcome:* Adding them up takes 2.9 s of 1,388 s of processor time over ten one-minute passages
    of a feature film (all six rule sets, 8 threads, 2026-12-27), so 0.2% is the most this can save.
  * *Root cause:* The parts are only known after the whole batch. Until then it would have to keep the bits
    of the strong transitions of all its frames, by estimate about 8 MB at 1080p.
  * *Revisit criteria:* Only if these bits are kept for another reason.

* **Leaving out turns before they are written into the flash counters.**
  * *Counted, not built:* On ten one-minute passages of a feature film in HD, writing the turns takes 65
    core-seconds. Scaled by the processor time of the whole check, that is about 670 on the whole film. On
    five public clips with all six rule sets it was counted how much of this could be left out. Of the words
    of 64 pixels that get written, two counters with the same state got the same turns in 0% to 4.1%. In 5%
    to 41% no turn changed a count. Most of these already take a short way (4.6% to 33.5% of all words), the
    others are 0.8% to 9.1%.
  * *Outcome:* The words with the same turns in two counters, and those that change no count and take no
    short way, are together 0.8% to 13.2% of the words of a clip. If every word costs the same, that is
    about 5 to 90 core-seconds of the film, before the cost of finding these words.
  * *Root cause:* A turn that changes no count still has to store its time, because the next turn is
    judged by it. In counting windows where no frame has a run on more than 25% of the picture, more
    could be left out: 64% and 79% of the words on two of the clips, 0% to 0.6% on the other three. But
    which counting windows those are is known only at their end, so the turns of a whole counting window
    would have to stay in memory. The film leaves little room for it either: the reported transition
    count is at least 1 on 78% to 80% of its frames for Ofcom, ISO, ITU-R and NHK/JBA, and on 95% for
    WCAG (see "Pass-2 deferral for luminance flash detectors" above).
  * *Revisit criteria:* A cheap sign, known before the turns are written, that no frame of a counting
    window will have a run on more than 25% of the picture.

* **Skipping the cells of moving flashes on frames that cannot need them.**
  * *Tried:* Counted how often the cells are needed, and built nothing. The search for flashes that move
    keeps counts per cell. On ten one-minute passages of a feature film in HD it took 27.7 of 1,758.6
    core-seconds.
  * *Measured outcome:* On four other, shorter passages (502 to 818 frames), the rules on the whole frame
    need the cells on 0.2% to 1% of the frames of the two calm ones, and on up to 15% of the frames of the
    others. Two counts are read by rules that measure in a window. One needs the cells on 81% to 100% of
    the frames of all four, the other on 2% and 5% of the calm frames and on over 90% of the others. The
    saving was estimated, not measured, at under 0.5% of the processor time.
  * *Root cause:* Only the exact total of the changed pixels shows that a frame does not need the cells.
    Getting that total is most of the work of the function that fills the cells from the changed words
    (about 9.4 of the 27.7 core-seconds). A limit that costs almost nothing, 64 pixels for each word with
    a change, still lets 54% to 100% of the frames through for one of the counts of the whole frame. It
    was not counted fully for all of them.
  * *Revisit criteria:* A cheaper upper limit on the changed pixels of a frame, below the area that the
    rules ask for on most frames.

* **The masks of the pixels that may turn, with named instructions.**
  * *Tried:* `turn_mask_q_block` compares 16 pixels at once, but puts each of its three masks together bit by
    bit. On x86-64 the comparison and the masks were named with the crate `wide`, with one instruction for 16
    bits of a mask. A test compared both ways bit for bit, and six planted faults were found.
  * *Measured outcome:* No gain against the same program without it: +0.46% ± 0.29 processor time on ten
    one-minute passages of a feature film in HD (four runs of each program for each passage, 16 reserved
    processors, in the small parallel pass because of `--memory 14GB`). On GitHub's Linux runners, as in the
    next entry, the mean of five public clips was 0.00% (-0.17% to +0.18%). A sixth clip, at 60 frames per
    second, never runs this loop and changed by +0.01% ± 0.07 (18 pairs). The reports were the same.
  * *Root cause:* Not proven. On the film the function takes about 1.3% of the processor time and the bit by bit
    part about a quarter of it, so naming the masks alone could gain no more than about 0.4%.
  * *Revisit criteria:* As for the entry on `filter_dense_directed_*` above.

* **Short turns of 16 pixels at once with named instructions.**
  * *Tried:* On x86-64, `detect_short_turns_bits_inner` worked out the short turns of 16 pixels at once with
    the crate `wide` ([ADR 0681](adr/0681-explicit-vector-instructions-come-from-the-crate-wide.md)) where all
    16 had a direction and at least 3, 6 or 10 of them could have turned or gone on. Below that limit the
    loop went from pixel to pixel as before.
  * *Measured outcome:* The inner loop alone took 61 to 103% of its time on rows of three passages of a
    feature film. The whole check, against the same program without it, on GitHub's Linux runners (4 threads,
    both reports, 24 pairs of runs for each clip of the public reference media): from 3 pixels on a mean of
    -0.07% processor time over five clips (-0.51% to +0.73%), from 6 pixels on 0.00% over four clips (-0.20% to
    +0.51%), from 10 pixels on +0.20% (-0.06% to +0.81%). A sixth clip, at 60 frames per second, never runs
    this loop and still changed by -0.38% ± 0.09 (18 pairs): two builds differ by that much on their own. The
    reports were the same.
  * *Root cause:* Not proven. Likely, as for the entry on `filter_dense_directed_*` above: a group of 16
    costs the same with 3 possible turns as with 16, and most groups have few.
  * *Revisit criteria:* As for that entry. The function shared by two counters has the same shape. Its loop alone
    took 74 to 96% of its time and gained less on two of the three passages, so its trial was not built into the
    program.

* **Putting off the counts of the levels 4 to 7 to the end of a tile.**
  * *Tried:* The bit-sliced counters put off the changes of the levels 0 to 3 to a carry-save adder and count
    the bits once per tile. The levels 4 to 7 were added to it, so that `change_levels_from_three` no
    longer had to test each of them for changes or count their bits. Counters with a histogram of tiles kept their way.
  * *Measured outcome:* Against the same program without it, -0.14% ± 0.39 processor time on three one-minute
    passages of a feature film in HD (six runs of each program for each passage, 16 reserved processors, in the
    small parallel pass because of `--memory 14GB`), and -0.14% ± 0.16 on the mean of six public clips, from
    -0.75% to +0.37%, on GitHub's Linux runners as in the entry on short turns. The reports were the same. The
    gain is too small to keep the change.
  * *Root cause:* Not proven. A likely reason: each tile has more adders to clear and to empty, which may take
    back a part of what the branches cost.
  * *Revisit criteria:* When the counters are changed anyway, or on content where most pixels hold four or more
    runs.

* **Counting the outer blocks of a rectangle back one by one.**
  * *Tried:* On [state 5](#states-of-the-code-between-070-and-100), which measured the rectangle in nearly every
    frame, a rectangle alone no longer started the running counts of a group. The search went from the outside in
    and counted each block it met back to its frame.
  * *Measured outcome:* On 2026-12-27, against that state with 24 threads and all six rule sets, the medians
    of twelve pairs were 99.8% to 102.1% of the processor time on the five clips of
    [the table for these rectangles](#rectangles-near-the-limit-of-extended-flashing), each played once, with
    the same reports.
  * *Root cause:* Counting a block back costs more than stepping its running count, and most groups asked
    for the rectangle in many of their frames.
  * *Revisit criteria:* Only where few frames of a group need a rectangle. The trial was not repeated since
    only frames near the limit need one.

* **Following the samples of the moving-flash warning beside the next batch.**
  * *Tried:* The commit of a batch follows the lit area of its frames on one thread while the others wait. In
    the trial that work ran in another `bands.join` around Phase 1b of the batch and Phase 1 of the next.
  * *Measured outcome:* The commits of three one-minute passages of a film took 0.64 s in all instead of
    0.87 s. The whole check of ten passages took +0.93% time (standard error 0.63%) and +1.03% processor time
    (0.46%), on 16 threads with 4 runs of each program. Reports and peaks stayed the same.
  * *Root cause:* Not known. The gain could be 0.3% at most, and one more join in the longest step of the first
    pass can cost as much.
  * *Revisit criteria:* When the commit holds more serial work that can move along with it. Time the whole
    check first.

* **Turning points with AVX2 masks around the loops for single pixels.**
  * *Tried:* On 2027-01-01 a trial build gave `flash/detection.rs` masks of 16 pixels with AVX2 and kept a loop over
    the set bits for the rest. Five variants went further: vector code for the continuing turns in chunks of 8 pixels,
    the same only for blocks with 12 or more of them, a fourth mask for pixels whose 16-bit difference is zero, the
    undecided pixels resolved inside of the joint detector, and the rare cases moved out into functions of their own.
  * *Measured outcome:* The masks alone made this part 10 to 11% faster, which is about 1% of the whole check. The
    five variants cost 4 to 15% in these functions or 1.3 to 2.3% of the whole check on one-minute passages of the
    1080p *Dominion*.
  * *Root cause:* Each variant added a branch for each chunk or block, and the function grew beyond the 32 KiB of the
    first instruction cache and beyond 16 live registers. A call to a function without AVX2 inside the loop also costs
    a `vzeroupper` and the saving of all registers.
  * *Revisit criteria:* Only as one short function that computes every pixel of a block without a branch.

* **A narrower state of the turning points.**
  * *Tried:* On 2027-01-01 the state took 6.4 bytes per pixel instead of 12: the 16-bit value, three planes of single
    bits, and a range for each block of 64 pixels in which nothing can turn.
  * *Measured outcome:* 34 MiB less memory, but 18.1 core-s more on three one-minute passages of the 1080p *Dominion*.
    The range alone cost 5.1 s.
  * *Root cause:* Six arrays and three bit planes take more instructions to read and write than the narrower state
    saves in the caches. The range is empty as soon as two pixels of a block differ by more than 20 cd/m2.
  * *Revisit criteria:* With a layout in one piece that needs no unpacking, or when the memory matters more than the
    time.

* **Cheaper bookkeeping of the counters.**
  * *Tried:* On 2027-01-01, three changes in trial builds: `RunTally` follows only blocks that changed, a ring of 48
    places instead of 64 for the starts of runs, and one counter for the same rule under both photometric models.
  * *Measured outcome:* The first cost 2.0 core-s on three one-minute passages of the 1080p *Dominion*. The second
    failed `a_run_that_grows_strong_has_the_start_a_search_of_the_ring_finds`. The third cost 7.7 to 12.9 core-s on
    one passage and saved no memory.
  * *Root cause:* Following the changes costs more than the short scan it avoids. The strength of a run looks back up
    to 63 frames, so 48 places lose starts. One pixel that differs between the two models makes the second counter
    allocate everything, and the pair that was shared before no longer is.
  * *Revisit criteria:* The third when a counter allocates single tiles and the present pairs stay as they are.

* **Dispatch to AVX2 for functions that work on single bits.**
  * *Tried:* On 2027-01-01 whole functions of the counters, the tiers, the maps and the red check were compiled a
    second time for AVX2 and chosen while the program ran, without a new inner loop.
  * *Measured outcome:* With the choice at the level of a band, `film_speed` with all six rule sets took 6 to 9% less
    time. On the whole 1080p *Dominion* the processor time fell by only 3 to 5%, together with about 40 other changes,
    and the check did not get shorter. Where the choice was made for each block, or a closure was not inlined,
    functions got 3 to 28% slower.
  * *Root cause:* The gain is that of `popcnt` and `tzcnt`. A closure or a helper that is not inlined loses the
    instruction set, and each call across that border costs a `vzeroupper` and saved registers. Dense blocks lose with
    one step per set bit.
  * *Revisit criteria:* None for code without wide instructions. Choose once for each band, and mark each helper with
    the same `#[target_feature]`.

* **Started pixels of a block into the flash maps in one step (`Started::add_blocks`).**
  * *Tried:* The band driver hands the blocks of a tile with started pixels to the maps as a list, and an AVX2 kernel
    with `popcnt` counts the two or three map pieces of each block.
  * *Measured outcome:* Whole checks of two one-minute passages of a 1080p feature film under all six rule sets (4 threads, `--memory 5GB`, reports the same): instructions `2,216.2 G` to `2,212.8 G`
    (`-0.15%`), cycles `946.7 G` to `950.0 G` (`+0.36%`, inside the noise of about 1% between rounds). `Started::add`
    is `2.4` of 234 core-s on the two passages.
  * *Root cause:* Not examined beyond the counts: the instructions fall and the cycles don't, so the time is probably
    in reading and writing the map cells, not in counting bits.
  * *Revisit criteria:* When the maps exceed 2% of a profile, or when the started pixels of the band driver are
    restructured anyway.
* **Sharing counter work between rule sets, and skipping tiles without a change.**
  * *Tried:* Nothing was changed. Temporary counters in a build of v1.0.2 counted, for each tile of two rows and each
    frame of three passages (p1, p3 and p7) of a 1080p feature film, how many of the 60 blocks have transitions in each of the eight detections,
    how often two detections have the same masks, and how many tile-frames are unchanged.
  * *Measured outcome:* Unchanged tile-frames: `0.0%` (p1), `1.5%` (p3), `0.3%` (p7). Equal masks by block: tcut =
    tall `86%` to `99%`, jcut = jall `85%` to `98%`, trace = jall `93%` to `99%`, tcut = plong `50%` to `66%`, plong =
    pshort `5%` to `9%`. The twin pairs (tcut, tall) and (jcut, jall) already share those blocks (2 to 19 of 60
    detached); the pair (plong, pshort) has 47 to 56 of 60 blocks detached and is two counters in practice. Blocks
    with a transition in a tile-frame: 27 to 48 of 60 in the busy detections, 10 to 30 in the others.
  * *Root cause:* The sharing that the masks allow is in the program already, and film grain changes nearly every tile
    in every frame.
  * *Revisit criteria:* Video with large still areas (screen recordings, animation), where skipping unchanged tiles
    could pay; or a detection that makes plong and pshort agree.

* **Red cells of moving flashes only when a frame asks for them (counted, not built).**
  * *Tried:* The cells of the red transitions are counted for every tile, whether a rule reads them or not. Temporary
    counters on 1,400 frames each of three one-minute passages of a 1080p feature film, two light and one heavy,
    showed on 2027-01-02 how often they are read. The idea was to keep the bits of the transitions and to count the
    cells later.
  * *Measured outcome:* The red cells are needed in 14 of 5,781 and 204 of 4,446 pairs of a frame and a rule in the
    light passages, and in 377 of 5,587 in the heavy one. Counting the cells of a tile takes 68 ns with AVX2, 180 ns
    before.
  * *Root cause:* The bits take 7.7 KB for a band and frame, the cells 1 KB. Writing and keeping the bits would, by
    estimate, cost most of the 68 ns again.
  * *Revisit criteria:* When the bits of the red transitions stay in memory until the end of a batch for another
    reason.
* **Counts of 32 bits for the columns in the window test of the synchrony gate.**
  * *Tried:* The test slides a window down the picture with one count for each column. On 2027-01-02 an AVX2 form kept
    these counts in 32 bits, so that one form served every height. It was timed in a small program on made-up 1080p
    sets with 10% to 70% of the pixels set, one thread, two runs.
  * *Measured outcome:* 0.47 to 0.84 ms for a direction, against 0.27 to 0.51 ms with 16 bits. The computer was slower
    during the runs with 32 bits, so both were also compared with the tables of sums timed in the same run: 32 bits
    take 30% to 70% longer.
  * *Root cause:* Not proven. A register holds 8 counts in place of 16, so each step over the columns takes twice the
    instructions.
  * *Revisit criteria:* None for pictures of up to 65,535 rows. Higher windows, and processors without AVX2, take a
    plain form with 32 bits ([ADR
    0741](adr/0741-windows-are-tested-64-positions-at-a-time-from-counts-of-the-columns.md)).
* **Fine patterns: four strips side by side in one vector, and a loop over the widths.**
  * *Tried:* On 2027-01-02 two AVX2 forms of the filter for fine patterns were timed against the plain one in a small
    program, one thread, the best of 60 runs on a made-up 1080p frame. 30% to 60% of its regions of 96 by 64 pixels
    held changes. The first form puts four strips of 48 columns next to each other and counts the boxes in binary
    digits, by rows that come and go. The second takes four rows of one strip, once with its steps in a loop over the
    widths and once with the steps written out.
  * *Measured outcome:* Microseconds for the frame, by the share of changed pixels in these regions. Each form ran
    with the plain one.

    | Form | 2% | 10% | 30% | 60% |
    | --- | ---: | ---: | ---: | ---: |
    | Four strips side by side | 758 | 1,261 | 1,363 | 1,440 |
    | Plain, same run | 169 | 979 | 2,374 | 4,921 |
    | Four rows of a strip, steps in a loop | 276 | 1,332 | 1,876 | 2,191 |
    | Plain, same run | 230 | 1,190 | 2,813 | 5,639 |
    | Four rows of a strip, steps written out (in use) | 148 | 534 | 683 | 764 |
    | Plain, same run | 181 | 1,088 | 2,673 | 5,233 |

  * *Root cause:* Read from the code, not measured apart. With strips side by side the sums along a row come before
    those along a column, so every addition has the most digits, and no strip can stop early. In the loop the compiler
    didn't know how many digits a sum has and kept all eleven in memory.
  * *Revisit criteria:* None for the strips side by side. The loop again when a compiler unrolls it: the function then
    has no array of eleven vectors on the stack.

* **Reading the states of the turning points ahead, one value per cache line.**
  * *Tried:* On 2027-01-02 a trial build read one value of every cache line in a tight loop before the frames of a
    tile, so that the waits for memory overlap: once only the states of both detectors, once also the luminance of the
    two frames before. A prefetch instruction needs `unsafe`, which the core forbids.
  * *Measured outcome:* Whole checks of two one-minute passages of a 1080p feature film, all six rule sets, 4 threads,
    `--memory 5GB`, two rounds, same reports. Quiet passage: +0.9% cycles (states) and +2.4% (states and luminance),
    while a switch that changes nothing in this form gave +1.8%. Dense passage: -0.2% and -2.1%, and the switch
    without effect -2.0%. So no gain beyond the noise. In a timing program with four copies at once a call had taken
    10% to 23% less.
  * *Root cause:* Not proven. 27% of the cycles of the turning points and 40% of those of the short turns are stalls
    on main memory, but together that is 2.0% of a whole check, and the states are only part of what a tile loads.
  * *Revisit criteria:* When the core may use a prefetch instruction, and the stalls of both detectors are above 4% of
    the cycles of a check (`memory_stalls.mem`).
* **A state of the turning points in a 16-bit and an 8-bit array (worked out, not built).**
  * *Tried:* On 2027-01-02, instruction by instruction for 32 pixels with AVX2: the high 16 bits of the newest
    extreme, its low 8 bits and the direction in three arrays, in place of the 8 bytes per pixel of today. This is not
    the layout with bit planes and a range for each block that is listed here as "A narrower state of the turning
    points".
  * *Measured outcome:* At best a third fewer instructions in the kernel, and 7 bytes per pixel instead of 8. The low
    bits decide in 7.5% to 19% of the blocks of 64 pixels (calls recorded from eight passages of a 1080p feature
    film).
  * *Root cause:* Where the high bits differ by exactly 0 or 20 cd/m2, the low ones decide. That is too often for a
    rare way of its own, so each comparison has to read both arrays. Luminance above 255.99 cd/m2 would need a second
    format.
  * *Revisit criteria:* When the luminance itself is kept in 24 bits or fewer everywhere.
* **Other forms of the AVX2 kernels for turning points.**
  * *Tried:* On 2027-01-02, beside the kernels in the program, which take 32 pixels at a time without a branch for
    single pixels: 64 pixels at a time, the 13 mask words and the counters written after every 32 pixels, blends out
    of xor and and (or subtract and add) instead of `vpblendvb`, and a branch around groups without a joint or a
    strong transition (only counted).
  * *Measured outcome:* On recorded calls, efficient cores of a Core Ultra 9 285: 64 pixels 10% to 15% slower. Masks
    after every 32 pixels 5% to 8% slower. The blends no gain and 6% slower. The branch would save less than 3% of the
    kernel.
  * *Root cause:* With 64 pixels the results of the first step went through memory, and only 10% to 56% of the blocks
    are quiet, against 44% to 76% of their halves. LLVM turns both other blends back into `vpblendvb`. Of the groups
    with a transition 20% to 66% have a joint one, and 25% to 64% of all groups have a strong one, so the branch can't
    be predicted.
  * *Revisit criteria:* 64 pixels with registers of 512 bits. The blends on a processor where `vpblendvb` costs more
    than four additions, in a form that LLVM doesn't recognise. Worth at most 4% of the kernel.
* **AVX2 forms of the detectors that only the detailed replay calls (counted, not built).**
  * *Tried:* On 2027-01-02 the profiles were searched for `detect_short_turns`, `detect_extrema_band_sparse_counted`
    and `detect_lookback`, which have no AVX2 form.
  * *Measured outcome:* About 45 of 2,219 core-s over ten one-minute passages of a 1080p feature film (24 threads),
    which replay far more than the film as a whole. In a cut of three minutes whose replay has the form of the film's:
    10.1 of the 318 core-s of the replay.
  * *Root cause:* The detailed replay is 7.4% of the whole film, and its time is in the search for stripes. So these
    detectors are about 0.2% of a check of the film.
  * *Revisit criteria:* When they are above 1% of the profile of a whole film.

### Red flash and lazy red share

* **Removing `min_ratio` or inserting conditional `SHARE_WAS_TURNING_BIT` writes in `RedShare8`.**
  * *Tried:* Added a conditional `SHARE_WAS_TURNING_BIT` write in `RedShare8`'s hot loop, then
    tested removing `min_ratio` altogether.
  * *Measured outcome:* Conditional write regressed Pass 1 by `+21 s` on the full film; removing
    `min_ratio` regressed `ShareBand::advance`/extrema CPU by `>3%`.
  * *Root cause:* `min_ratio` eliminates exact red-share work on non-red pixels cheaply, provided
    its fast loop stays write-minimal and branch-lean.
  * *Revisit criteria:* Keep `min_ratio` intact; do not add conditional writes to its hot loop.

* **Splitting fused dual-detector Tier-1 `RedShare8` passes, halving `SHARE_RATIO_SCALE` (`4096 ->
  2048`), adding `block_special_mask` / `clamped_grey_mask`, or extra per-block metadata arrays.**
  * *Tried:* Split `lit_a | lit_b` union into separate `a` and `b` passes on `bmr_qa != bmr_qb` or
    `bmr_qa == 0`; added `block_special_mask` and Ofcom `clamped_grey_mask`; halved
    `SHARE_RATIO_SCALE` to `2048`; added `block_zero_mask`, `block_wt_mask`, and
    `block_max_ratio_q16` (`+768 KiB`) while raising dense gather threshold from `> 4` to `>= 24`;
    split `filter_nonred_both` into two `filter_nonred_one` calls; and inlined duplicate
    `share_pair_todo_nonred_fast64` + `lit_a_only`/`lit_b_only` copies.
  * *Measured outcome:* Every variant regressed `red(share)`: `+2.0%` to `+2.85%` total cycles
    (`block_special_mask` / inlined `lit_*` copies), `+1.6%` to `+1.9%` cycles (`+71B` to `+85B`
    instructions) when splitting `filter_nonred_both`, `+8%` to `+15%` when splitting `can_union` /
    `bmr_qa != bmr_qb` / `SHARE_RATIO_SCALE = 2048`, and `+14.0%` to `+41.0%` for the `+768 KiB`
    metadata arrays + `>= 24` gather threshold.
  * *Root cause:* Splitting fused dual-detector passes doubled RGB de-interleaving, LUT loads, and
    `eval_safe_gb` work; `SHARE_RATIO_SCALE = 2048` doubled `+1` rounding slop; extra metadata
    arrays spilled L1/L2; raising the gather threshold pushed 5–23-pixel blocks onto branchy scalar
    `cttz` loops; and duplicating inlined expansions bloated `share_pair_with_tables` (`42.8 KiB`)
    well past the 32 KiB E-core L1I cache.
  * *Revisit criteria:* Keep Tier-1 passes fused and per-block metadata minimal; outline (do not
    duplicate) hot dense filters so `share_pair_with_tables_soa` fits in 32 KiB L1I.
  * *Since [ADR 0690](adr/0690-a-rising-red-share-is-told-from-the-code-values.md):* The two detectors
    take their first test apart again on 8-bit BT.1886 video. That test needs neither the light tables
    nor a de-interleaved copy for each detector, so most of the work that the split doubled is gone. A warm
    picture under WCAG and Ofcom still takes 2% longer. The figures are under
    [A rising red share from the code values](#a-rising-red-share-from-the-code-values).

* **Finer steps for the stored red share of a pixel after a red.**
  * *Counted, not built:* After a red, `min_ratio` holds the lowest red share of a pixel in 5 bits and the
    colour of that red in 9. A quick test on them settles most pixels, and the others go on to the exact
    test. On ten one-minute passages of a feature film in HD with all six rule sets, counted on every
    eighth block of 64 pixels, 23.2% of the tested pixels went on. An exact share would settle 22.6% of
    these, an exact share and an exact colour 51.7%.
  * *Outcome:* Only `share_pair_todo_uv_soa` has less to do then, 27.8 core-seconds of the passages. If a
    pixel that is settled saves as much as an average one costs, these are the bounds for the whole film:

    | What is stored | Core-seconds saved at most |
    | --- | ---: |
    | Even steps in 6 bits, before the loss from one bit less for the colour | 42 |
    | Exact share | 66 |
    | Exact share and colour in more memory, before the quick test gets slower | 151 |

  * *Root cause:* 43% of the pixels that go on set a new lowest share or were red just before, so no
    stored value settles them. Of those that could be settled, more than half fail on the colour. The
    quick test itself takes about 280 core-seconds of the film and runs on every group of pixels. A value
    wide enough for the last row costs about 2 bytes more for each pixel and makes that test dearer.
  * *Revisit criteria:* Only with a finer colour in the same 16 bits. BT.709 uses 133 of its 512 values.

* **Two 8 KiB `RED_DIST_CLASS` (`32³ × 2-bit`) LUTs and branchy `GREY_UV_BT709` / 1-entry caches.**
  * *Tried:* Probed two 8 KiB (`16 KiB` total) 2-bit RGB-cell LUTs before register-only chromaticity
    checks; separately added four data-dependent fast-exit branches (`r == g && g == b` 512 B LUT,
    1-entry `(rgb, uv9)` cache, L1 and L∞ exits) around `fast_uv_packed_bt709_check`.
  * *Measured outcome:* The 16 KiB LUTs gave `0%` speedup on `detect_*_fifth_8` while inflating
    `share_pair_todo_nonred` (`2.69% -> 3.79%`); the four fast-exit branches added `+112M` to
    `+377M` branch misses (`+2.5%` cycles), and removing all four immediately cut cycles by `-4.69%`
    on motion excerpts.
  * *Root cause:* Adding 16 KiB of random-access LUTs atop `BeyondCache` (8 KiB) + `safe_gb`
    (12 KiB) + `lo16`/`hi16` (4 KiB) overflowed 32 KiB E-core L1D; four unpredictable branches cost
    far more than 6-cycle branchless integer arithmetic.
  * *Revisit criteria:* Keep sub-10-cycle scalar checks strictly branchless; any future LUT must be
    `<= 2 KiB` and probed only immediately before exact `chroma8_exact`.

* **Baseline-SSE2 3-byte AoS RGB envelopes / quarter-block `deinterleave_16`, `u64` dense ratio
  filters, per-8-pixel UV/ratio helpers, `UvCone`/`alpha_64`/6-step `RatioLadder`, `RECIP_HI_512`,
  and `pack_16_bools` in `flash/red.rs`.**
  * *Tried:* (a) 3-byte-strided `block_rgb_envelope` and quarter-block `block_max_ratio: [u16; 4]`
    with baseline-SSE2 `deinterleave_16`; (b) exact `u64` table ratio filter in dense 64-px loops
    (and 8-px chunked `u64` Pass B); (c) replacing 64-pixel block loops (`filter_uv_one_soa`,
    `filter_nonred_*_soa`) with per-8-pixel helpers (`eval_uv_chunk8_sse2`, `pmulhuw_ratio_chunk_8`,
    `UvLightTier`), concave-tangent/linear-cone `UvCone`/`alpha_64`/`safe_ok` pre-peels, 6-step
    `RatioLadder`, or bypassing `eval_safe_gb_soa` on `bmr_q >= 2049`; (d) standalone `RECIP_HI_512`
    + `0x7FFF` sentinel chunk skip; (e) replacing `pack_flags_64` with `pmovmskb`-lowering
    `pack_16_bools` + `as_chunks::<64>()`.
  * *Measured outcome:* (a) `+1.97%` cycles on mixed-color clips (`block_rgb_envelope`) and `+14%`
    to `+43.6%` `red(share)` regression (`deinterleave_16`); (b) `+4.6%` total cycles (`+84.7B`
    instructions) for `u64` dense loop; (c) `+18.9%` to `+27.5%` (`eval_uv_chunk8_sse2`), `+11%` to
    `+17%` (`pmulhuw_ratio_chunk_8`), `+4.3%` (`safe_ok`), `+13.5%` to `+32.4%` (skipping
    `eval_safe_gb_soa` + `UvLightTier`), `+17.25%` (`RatioLadder` + `u64` Pass B), and `+10%` to
    `+11.2%` on warm/red scenes (`alpha_64` + `UvCone`, `-1.3%` net for `+1,100` LOC); (d) `-0.02%`
    wall / `-0.06%` `red_share` (neutral); (e) `+6.57%` `red_share` (`51×` drift) on the 20-slice
    benchmark.
  * *Root cause:* Baseline SSE2 lacks `PSHUFB` (making 3-byte AoS de-interleaving scalar-heavy) and
    64-bit integer SIMD multiply/compare (`pmulq`/`pcmpgtq`); per-8-pixel helper calls and extra
    pre-peel branches broke tight 64-pixel register-resident loops and E-core L1I; `eval_safe_gb_soa`
    already filters most pixels cheaply even when `bmr_q >= 2049`; and `pack_16_bools` disturbed
    LLVM's SIMD register allocation in the surrounding byte-ratio loops.
  * *Revisit criteria:* Keep 64-pixel block-level SoA `eval_safe_gb_soa` + `lo32/hi32` +
    `filter_uv_one_soa` intact on baseline SSE2; revisit `u64` or AoS-shuffle designs only on
    SSSE3/AVX2 targets.

* **Y'CbCr `Cr` tile skip and `light_changed_mask`-only skipping in `RedShare8`.**
  * *Tried:* Analyzed skipping `RedShare8` updates on non-red tiles with low `Cr` or unchanged
    `OfcomTable` luminance (`[16,16,16] -> [15,16,16]`).
  * *Measured outcome:* **Mathematically unsound  -  rejected before implementation.**
  * *Root cause:* `ShareExtrema::advance` must maintain minimum non-red `turning`, `origin_frame`,
    and `PHASE_DARK` `continuous_from` on non-red pixels for future jumps into saturated red, and
    under `OfcomTable` (`table[0..=16]` constant), code changes with zero luminance delta still
    update `turning` and `origin_frame`.
  * *Revisit criteria:* Never under the exact `ShareExtrema::advance` specification.

* **Deferring windowed WCAG `BT.1886` `RedShare8` (`LazyRedShare` Level-1/1.5 and `4×4` lattice
  `ShareExtrema` certifier).**
  * *Tried:* Extended `LazyRedShare` (which succeeded on `WholeFrame` `OfcomTable`, `2.7%` candidate
    frames, `0` fallbacks, `13×` cheaper than eager) to windowed `WCAG 2.3.1` (`341×256` window,
    `21,824 px = 1.05%` of 1080p) using stateless Level-1/1.5 certification and then an exact
    stateful `1/16`-rate `4×4` lattice `ShareExtrema` tracker.
  * *Measured outcome:* Failed on the full 1080p feature film despite winning on short excerpts:
    stateless Level-1/1.5 hit `65,480` candidate frames (`36%` of the film), burned `~3,000 core-s`
    in background certification (nearly `2×` eager `BT.1886` `RedShare8`'s `1,609 core-s`), and
    still left `82` frames uncertified up to frame `170,813` (triggering a `310 s` full-film disk
    replay, `22.5 min` wall or `30 min` timeout). The `4×4` lattice tracker still left `89` frames
    uncertified up to frame `170,812` (`23.48 min` wall, `+338 core-s` Pass-1 red CPU plus `+310 s`
    disk replay).
  * *Root cause:* At WCAG's `1.05%` window threshold, real feature films sustain genuine `RedShare`
    activity through the end of the film, and lit non-red pixels carry unbounded `min_ratio` state
    back to the last dark/red reset; any uncertified late frame forces a `1..=max_uncert` disk
    replay that dwarfs eager Pass-1 `RedShare8`.
  * *Revisit criteria:* Keep `LazyRedShare` strictly for `WholeFrame` cohorts (`Ofcom`, `ISO`, or
    `ITU-R`/`NHK`-only runs without `WCAG`). Only revisit WCAG deferral if exact local settlement
    guarantees `max_uncert == 0` with zero disk replay.

* **Finer steps for the limit of the quick red check (tried in
  [#1072](https://github.com/martinfrancois/seizurecheck/issues/1072), not kept).**
  * *Tried:* The quick check compares a block of 64 pixels with one limit, rounded up to one of 16
    steps (`Q_BUCKETS`), in the range that matters most by up to half. The trial had 89 steps, eight
    for each doubling, so that fewer pixels go on to the slower check, `filter_nonred_one_soa`.
  * *Bound:* A simulation on two calm passages of a feature film (1080p, 25 frames per second, 300
    frames each, every 48th row). The pixels left fell from 61% to 40% and from 40% to 18%, and the
    blocks with more than 4 pixels left from 73% to 59% and from 49% to 30%. The slower check takes
    2.1 of 62 to 67 core-milliseconds a frame, so the blocks promised 0.6% to 1.2% of the time.
  * *Measured outcome:* All six rule sets, musl release builds that differ in this change alone. The
    base was commit 8154e494 with the changes then waiting for 1.0.0. Callgrind counted 98.43 to
    98.30 billion instructions (-0.13%) and 85.06 to 84.73 billion (-0.39%) on 152 frames of each
    passage with 24 threads. Four runs of each program that took turns on 16 threads gave a paired
    difference in processor time of -0.9% (from -9.0% to +2.0%) on 818 frames and +0.7% (from -1.2%
    to +1.2%) on 804 frames, so no gain shows. Four other clips gave -1.6%, 0.0%, +0.7% and +1.0%.
    The JSON reports of the last run of each program were the same.
  * *Root cause:* Far more blocks go on in the program than in the simulation: 95% and 98% of the
    checked blocks before, 93% and 92% after, where the simulation had 78% and 55% before. Why they
    differ was not found. The slower check reads all 64 pixels unless at most 4 are left in each
    half of the block, and its cost per call fell by under 2%. The quick check itself got 2.5% and
    8% dearer.
  * *Revisit criteria:* When a simulation reproduces the program's 95% and 98%, or with a limit for
    each 16 pixels.

* **One check of the red share for a batch of frames (bounded, not built).**
  * *Idea:* Keep the least red and the most green and blue of each pixel over the frames of a batch,
    and check the red share once for all of them where no frame shows a saturated red. Exact, without
    a second reading of the file.
  * *Bound:* A simulation on two calm passages of a feature film (1080p, 25 frames per second, 360
    frames each, every 24th row). Over 4, 8 and 20 frames the check settles 90%, 84% and 73% of the
    pixels in the first passage, and 62%, 43% and 22% in the second. Of the blocks of 64 pixels it
    settles 37% and 7% over 20 frames.
  * *Root cause:* Red, green and blue reach their extremes in different frames, so the combined
    colour is less red than any that was shown. The passage where red costs most gains least.
  * *Revisit criteria:* With a cheap bound of the share itself for each frame, not of its three
    parts.

* **Merging the red work of rule sets that share a formula (looked for, none found).**
  * *Outcome:* WCAG, ITU-R and NHK/JBA already share one red share on every frame. Ofcom and ISO
    share another, which is put off
    ([ADR 0403](adr/0403-lazy-red-share-certification-for-whole-frame-cohorts.md)). The Trace Center
    2024 proposal follows none. The check of single channels already reads both photometric models at
    once.
  * *Revisit criteria:* When Ofcom's and ISO's red share has to be followed on every frame too.

* **Vector code around the tables of the red share.**
  * *Tried:* On 2027-01-01, six variants in trial builds: a wide product of 16-bit values through an array, a second
    loop for dark blocks, the limit and the byte of a colour in one table of 32 bits, the tables read before the byte
    tests, the last pair of colours kept, and the steps for a block in functions of their own.
  * *Measured outcome:* `filter_uv_one_soa` got 9 to 19% slower with the first two, `detect_sampled_fifth_8_soa` 28%
    slower with the tables first. The others cost 0.6 to 2.6% of the whole check on one-minute passages of the 1080p
    *Dominion*.
  * *Root cause:* Single table entries have to be put together into a vector, which costs more than the arithmetic
    saves, and every variant needed more than 16 registers. The wider table takes 3 instead of 2 KiB of the first data
    cache.
  * *Revisit criteria:* When the values come from arithmetic instead of tables, and the product is one instruction.

* **The red share under WCAG and NHK only where a flash could fail.**
  * *Tried:* The lazy measurement of the whole-frame red share was examined for the two rule sets that count in
    windows, with the figures of an earlier run of the whole 1080p *Dominion*.
  * *Measured outcome:* 65,480 frames, 36% of the film, would be candidates, about 3,000 core-s instead of 1,609, and
    some 85 frames would need another reading of the file of 310 s. Not built.
  * *Root cause:* The window of WCAG reacts to too many red frames, and one pixel with a slow red change is enough for
    the relaxed tier.
  * *Revisit criteria:* With a cheap proof for whole windows that rules out 90% of these frames.

* **Other tests for a pixel that is still near its last red (counted, not built).**
  * *Tried:* On 2027-01-01 recorded tiles of three one-minute passages of a 1080p feature film, two light and one
    heavy, were replayed through the red check. It was counted how many pixels each test would settle without the
    distance on the diagram: one or two limits for each pixel on a weighted sum of green and blue against red, with
    nine weights; a box of `g / r` and `b / r` for each pixel that grows with the picture; and a fixed area that is
    near every red, which needs no state.
  * *Measured outcome:* Of the pixels near their last red the best single limit settles 48% and 60% in the light
    passages and 42% in the heavy one, the best two 54%, 64% and 47%, the fixed area 10% to 17%. The box leaves 4.1%,
    9.0% and 6.2% of the changed pixels open, and at least one in 24%, 38% and 49% of the blocks of 64. The three
    straight lines for each cell of the diagram that the program uses now settle 99.0% of the near pixels.
  * *Root cause:* One or two limits follow the edge of the area near a red badly. With so many open pixels most blocks
    would need the whole test as well. A pixel outside its box also has to work out a new box; what that costs was not
    measured.
  * *Revisit criteria:* A test with at most two limits that settles over 98% of the near pixels on recorded tiles, or
    a box that leaves a pixel open in under 5% of the blocks.
* **The distance from the last red worked out in 16 bits.**
  * *Tried:* On 2027-01-01 an AVX2 kernel took the light from the codes with a polynomial for `x^2.4` and compared the
    distance with the limit, all in 16-bit numbers. It was built and timed on the recorded tiles of the entry above,
    with one thread.
  * *Measured outcome:* It settles 99.5% of the near pixels, the three straight lines 99.0%. The pass over the blocks
    took 19.6 million cycles a tile against 13 with the lines in a light passage, and 18.1 against 12.5 in the heavy
    one.
  * *Root cause:* Read from the two loops, not measured apart: a register holds 16 pixels in place of 32, and the
    polynomial is a chain of multiplications that wait for each other. The half percent more that it settles doesn't
    pay for that.
  * *Revisit criteria:* A rule whose distance the straight lines hold badly, under about 95% of the near pixels, or
    vectors of 512 bits.
* **One limit for a whole block, or for a quarter of it, before a red (counted, not built).**
  * *Tried:* On 2027-01-01, on the same recorded tiles, the strictest limit of the pixels in a block of 64 took the
    place of the limit of each pixel, and the same for halves and quarters of a block. A group with a pixel after a
    red can't be settled this way. The idea was to leave the state of the pixels in a settled group unread.
  * *Measured outcome:* Of the groups with a changed pixel, whole blocks settled: 53% and 24% in the two light
    passages, 28% in the heavy one. Halves: 65%, 34% and 41%. Quarters: 75%, 45% and 55%.
  * *Root cause:* In the second light passage and the heavy one 64% and 58% of these blocks hold a pixel after a red.
    The groups that stay open would pay for both tests, and the test of each pixel handles 32 of them at a time
    already.
  * *Revisit criteria:* Pictures in which over 80% of the blocks can be settled, or a profile that shows most of the
    time of this pass in reading the state of the pixels.
* **The first test of the sampled red detectors for several pairs of colours at once (counted, not built).**
  * *Tried:* On 2027-01-02, on the same recorded tiles, the pairs of colours that `detect_sampled_fifth_8_soa` and
    `detect_pair_fifth_8_soa` look at one by one were counted, and how each pair is settled.
  * *Measured outcome:* The pairs are 0.02% and 0.39% of the pixels in the two light passages and 0.70% in the heavy
    one, in 0.6%, 3.5% and 7.4% of the blocks. The first test, whether a colour is near every red, settles 62%, 73%
    and 50% of them. 17%, 2% and 25% are real transitions. A pair costs about 115 cycles by estimate, so the first
    test for many pixels at once would save at most about 0.15% of the whole check.
  * *Root cause:* There are few pairs, they lie far apart, and the test that vectors would speed up is the cheap one.
  * *Revisit criteria:* When the two functions are above 3% of the first pass in a profile (1.3% on 2027-01-02).

### Pattern scanning, probing and compaction

* **Keeping the proof that a line or block holds no stripes while it hardly changes (counted, not built).**
  * *Tried:* On 700 frames each of four passages of a feature film the largest change of the luma from frame to frame
    was taken for every row, column and block of 64 by 16 pixels. The idea was to prove a line with a margin once and
    to keep the proof while nothing on it changes by more than the margin.
  * *Measured outcome:* Rows that change by at most 4 codes: 1%, 13%, 7% and 4% of them. Columns: 4%, 22%, 8% and 4%.
    Blocks: 15%, 46%, 18% and 10%. A block whose proof holds while it changes by at most 6 codes has to be proved
    again in 81%, 41%, 78% and 89% of the frames.
  * *Root cause:* A line crosses the whole picture, so one moving thing ends its proof. The camera moves and grain
    changes the rest.
  * *Revisit criteria:* Drawn pictures and recordings of a screen, where whole lines stay as they are.

* **Writing lists of edges from a log, for the lines that may hold a strong run.**
  * *Tried:* A kernel with AVX2 read 16 neighbouring lines at a time and tested with brackets for the place of each
    edge whether a line may hold a strong run. It kept no lists. It wrote every step with an edge to a log (38 bytes),
    and after each group of lines it built the lists of the lines that had passed the test. Two forms: for the part of
    the lines that is read first, and for the searches of every line too.
  * *Measured outcome:* Three one-minute passages of a 1080p feature film (dense, sparse and with the most stripes),
    all six rule sets, 4 threads on reserved performance cores, same reports. Instructions fell by 7.4%, 6.9% and 1.8%
    with the second form. Clock cycles fell by 5.0%, 3.9% and 4.1% in the first round and rose by 4.6%, 3.8% and 5.7%
    in the second one with the programs in reverse order: -0.3%, -0.1% and +0.7% on average. Misses of the last cache
    rose by 1% to 16%.
  * *Root cause:* An edge in a list needs two samples of the plane. At the end of a group their rows have left the
    caches again. Building the lists caused 225 of the 1,181 million misses of the whole stripe search on the dense
    passage and was the largest single source in the profile.
  * *Revisit criteria:* When a reader of the lists needs neither the exact place nor the extreme of an edge, so that
    the log alone is enough.
* **Filling the lists of all lines in the kernel, strip by strip, with every edge at its exact place.**
  * *Tried:* As above, but after each strip of rows the kernel pushed the strip's edges to the lists of their lines
    and settled the place of each edge while its samples were still in the cache. So the probes afterwards had little
    to do, and a line without a strong run was known at once.
  * *Measured outcome:* The same three passages, 4 threads on reserved processors, one round, same reports:
    instructions -10.3%, -6.3% and -4.4%, clock cycles +0.3%, +1.0% and +2.6%. Peak memory stayed within 0.1 GiB.
    There was no second round, because fewer instructions without fewer cycles were no gain.
  * *Root cause:* Pushing the edges took the most time of all functions: 7.3 of the 31.3 thousand million cycles of
    the stripe search on the dense passage, with 332 of its 1,408 million cache misses. The ends of about 8,000 lists
    are spread over more memory than the second cache holds. The probes did shrink as planned, from 8.8 to 2.4
    thousand million cycles.
  * *Revisit criteria:* None for filling lists faster. A new attempt has to leave out the lists of lines that nobody
    reads afterwards.
* **Reading again only the groups of 16 lines that hold a line with a possible strong run (counted, not built).**
  * *Tried:* The same test with brackets was to switch off whole groups of 16 columns or diagonals, and the old scan
    was to read only the groups that were left. A count on planes of three passages of a feature film showed how many
    stay.
  * *Measured outcome:* 52%, 45% and 61% of the groups of columns and diagonals stay (dense, sparse, most stripes),
    but only 34%, 22% and 41% of their lines. With one dark limit at 160 cd/m2 47%, 44% and 60% of the groups stay.
  * *Root cause:* One line in 16 is enough to keep a group, and such lines are spread over the picture. So half of the
    plane would be read twice, the second time by the slower scan.
  * *Revisit criteria:* When the test lets so few lines pass that under a fifth of the groups stay. With exact places
    17% to 22% of the columns and diagonals held a strong run on the dense passage, so no test of lines can reach that
    there.
* **Bounding the striped area from brackets, without the exact places of the edges (counted, not built).**
  * *Tried:* The idea was to take every run that could be strong within the brackets of its edges, at its greatest
    length, and to skip the exact places if even that area stays within the limit of 25% of the picture. Counted on 39
    planes from three passages of a feature film, with the lines of the first part of the search and the bound by
    tiles that the search uses.
  * *Measured outcome:* With brackets the bound stays within the limit in 11 of the 39 planes, with exact places in
    26, and the exact area alone in 36. The other planes reach 29% to 90% with brackets. The 11 are mostly the quiet
    planes that are cheap already.
  * *Root cause:* Grain makes many short, nearly regular runs. A bracket a few samples wide is as wide as their
    stripes, so the test for equal periods lets them pass: 23% to 43% of the lines stay, against 3% to 19% with exact
    places.
  * *Revisit criteria:* When brackets are exact for nearly all edges, for example where the plane is read without
    steps of several samples, or for content without grain.

#### Mathematically unsound approaches and theoretical dead ends (not shipped)

* **Sub-50% column sampling (`x % 3`, `x % 4`) or sub-66.7% diagonal sampling (`d % 4 ∈ {0, 1}`,
  `d % 3 == 0`, `d % 2 == 0`).**
  * *Outcome:* **Mathematically unsound.**
  * *Proof:* Across a 16×16 tile boundary, `x % 3 == 0` or `x % 4 == 0` leaves both boundary
    columns `31` and `32` unsampled; placing stripes on `y ∈ {13, 14, 15}` and `x ∈ {1, 2, 3}`
    yields a coherent `70.83% >= 7/10` non-checkerboard pattern tile with zero sampled hits. For
    diagonals, fine runs check `d + 1` and coarse runs check `d + 2`; the exact minimum hitting-set
    density avoiding both distance-1 and distance-2 unsampled pairs on `ℤ` is `2/3` (`d % 3 != 2`).
  * *Revisit criteria:* Never under the current 16×16 cross-direction coherence rules (for `2-of-4`
    diagonals, only if a standard raises `band.finest >= 4.0 px`).

* **Whole-frame temporal pattern skipping (`time_on_screen = 0.5 s`) and unconditional `cov.full`
  cadence widening.**
  * *Outcome:* **Mathematically unsound for all-six.**
  * *Proof:* ITU-R BT.1702-3, Ofcom Annex 1, and NHK/JBA all set `text_states_time = false`, so
    `ShortPattern` triggers on even a single frame when `young > 25%`. `UncountedPattern` uses
    `Keep::IfItLasts` at `0.5 s`, and odd-line incoherent patterns are invisible to sampled scans,
    so full certification cannot exceed `0.5 s`.
  * *Revisit criteria:* Frame skipping applies only to single-standard runs where every selected
    standard has `text_states_time = true` (e.g., ISO 9241-391 alone).

* **Relaxed-threshold cross-photometry (`OfcomTable` ↔ `BT.1886`) single-pass `probe_q`
  certification.**
  * *Outcome:* **Mathematically unsound.**
  * *Proof:* Regularity (`within(3/8)`) is non-monotonic in contrast threshold `C`: a 6-pair
    `0`/`20 cd/m²` grating with a `13 cd/m²` intra-stripe ripple passes at `C = 20` (100% coverage)
    but breaks regularity at relaxed `C' = 11.15` (0% coverage, false negative). Moreover, because
    of the concave EOTF ratio across RGB, a `20 cd/m²` edge in one photometry only guarantees an
    `11.15–11.7 cd/m²` edge in the other (`9.13 cd/m²` at super-white `255`).
  * *Revisit criteria:* For an edge count alone, see the scan that clears line groups further down.
    Otherwise only zero-relaxation edge-count-only domination on identical-EOTF pairings
    (or dark `max_rgb <= 142` subsets, though line-wide dark-group skipping also regressed in
    practice because a single bright pixel disqualifies a 1,920-px line).

* **Sparse edge matrices, raw row-equality caching, and L∞-margin `TemporalPatternTracker`.**
  * *Outcome:* Abandoned on empirical measurement before shipping.
  * *Root cause:* Natural textured footage hits up to `98%` active row/column edge density
    (ruling out sparse matrices), handheld H.264 footage had `0%` exact row matches, and L∞-margin
    tracking over `prev_q` would add `+720 GB` of frame reads across the 2-hour film while a single
    moving block invalidates an entire 1,920-px row group.
  * *Revisit criteria:* Only for synthetic/screen-capture content with large stationary regions.

* **One scan that clears line groups for both photometric models, or for several frames (bounded,
  not built).**
  * *Idea:* Count edges only. A group of 16 lines with too few edges for a pattern at 11.15 cd/m2
    has too few at 20 cd/m2 under either photometric model, except above nominal white, where the
    bound is 9.13 cd/m2. Regularity plays no part in a count, so the counterexample to the relaxed
    probing above does not apply. A group with too few edges in the extremes of several frames has
    too few in each of them.
  * *Bound:* A count on the luma of two calm passages of a feature film (104 frames each, 1080p).
    Range over rows, columns and the two diagonals, in % of the groups:

    | Scan | Passage 1 | Passage 2 |
    | --- | ---: | ---: |
    | One frame, one model | 15 to 53 | 56 to 78 |
    | One frame, both models | 5 to 46 | 22 to 58 |
    | 4 frames together | 7 to 47 | 36 to 64 |
    | 8 frames together | 5 to 43 | 20 to 49 |

  * *Root cause:* The scan for both models comes on top of the two exact ones and clears at most
    58% of their groups in any direction. The groups that a scan of several frames clears have few
    edges and are the cheap ones, so little time is left to gain. How little was not measured.
  * *Revisit criteria:* If scanning a group without edges ever costs as much as one with many.

#### Scanning, tile layout and `EdgeQ` representation

* **Early `u8` proxy (`lane_group_u8`, `lane_count_u8`), early standalone/tile-converted `i16`
  scanners, and fused 3-direction `Cols + DR + DL` scanning.**
  * *Tried:* `u8` integer-cd/m² proxy scanning (`lane_group_u8`), byte-wide `lane_count_u8`,
    standalone full-frame `u32 -> i16` quantization (`~25 MB`/frame), tile-converted `i16` scanning
    with `Rows` quantization, and fusing Columns + DownRight + DownLeft into one block-aligned pass.
  * *Measured outcome:* All regressed vs clean L1D-hot `tile_q` scanning: `lane_count_u8` raised
    cycles (`74.2B -> 78.2B` on a clean excerpt), standalone/tile `i16` spent up to `31%` of P-core
    cycles in strided `u32` refinement or stack spills (`43.05–45.21 s` on 10-clip all-six), and
    fused 3-direction scanning added `+3.8 s` CPU on 10-clip Ofcom from simultaneous 3-direction
    live-state pressure.
  * *Revisit criteria:* Keep the compact L1D-hot `tile_q` `scan_q` design; never add a separate
    full-frame quantization pass or fuse 3 simultaneous directional state arrays.

* **Smaller pattern tile width `TILE_W = 96`, lazy `8×8` sub-block envelopes (`ensure_sub8_q`),
  direct-indexed skipped lanes without min/max reset, per-pixel `block_ranges` diagonal branches,
  and 3-state `BoundsOnly` smooth-block kernels.**
  * *Tried:* Shrunk `TILE_W` `240 -> 96`; computed lazy `8×8` `(min_q, max_q)` sub-blocks over
    `plane_q` with `2·longest` gap-splitting; skipped resetting min/max on direct-indexed skipped
    lanes; added per-pixel `block_ranges` branches in `scan_diagonals_row_major`; and extended
    `can_skip_slice_q_preq` to a 3-state `BoundsOnly` kernel.
  * *Measured outcome:* `TILE_W = 96` regressed from 2.5× more tile setup; `8×8` sub-blocks
    regressed `cov.scan` `+7%` to `+18%`; un-reset skipped lanes regressed `+21.7B` cycles (global
    min/max defeated `can_skip_slice_q`); per-pixel diagonal checks regressed 10-clip Ofcom wall
    `17.94 -> 18.44 s`; `BoundsOnly` yielded `~0.0%` net gain (`+0.84 s` wall on the 20-slice suite).
  * *Revisit criteria:* `TILE_W = 240` (`4.0 KiB`) already fits comfortably in L1D; revisit finer
    sub-blocks only if computed for zero extra memory reads during an existing pass.

* **Vector loads for the lines that `scan_step8_q` reads with gaps.**
  * *Timed, not built:* `scan_step8_q` is compiled once per way to choose its lines. The copies for
    every second and every third line load each of their eight samples on its own. In a program of its
    own they took 38.6 ns for eight lines, the copy for neighbouring lines 33.2 ns, and the best
    variant with vector loads saved 4%.
  * *Outcome:* On ten passages of a feature film these two copies take 26.6 core-seconds. Even at the
    speed of neighbouring lines they would save at most 3.7.
  * *Root cause:* The samples come from eight rows either way. The loads are a small part of the step.
  * *Revisit criteria:* If the lines of a strip ever lie next to each other in memory.

* **A step of the window search past two edges when a period is out of the band.**
  * *Tried:* A step of a run compares the period that ends at an edge with the one before it. When
    that period is out of the band, the next step fails too, because it needs the same period, so the
    window was started behind both.
  * *Measured outcome:* Two excerpts of *Tears of Steel* took 0.02% and 0.03% fewer instructions, and
    the same time.
  * *Root cause:* On ten passages of a feature film the brackets put the period out of the band in
    0.2% of the steps compared.
  * *Revisit criteria:* If many more edges reach the search with a period out of the band.

* **A comparison of the brackets of a whole line before the window search.**
  * *Tried:* The search walks back from the end of a window and refines edges until a step breaks.
    The brackets of up to 64 edges were compared in vectors first, so that the search went only to
    windows that no bracket rules out.
  * *Measured outcome:* On two excerpts of *Tears of Steel* the processor time with 4 threads changed
    by +0.5% and +0.8%. With film grain added in two strengths it changed by +0.6%, +0.6%, -0.8% and
    -0.8%, within the spread of the runs. The instructions stayed the same within 0.001%. All of
    this was in the small parallel pass, and on one thread for the instructions. The full parallel
    pass was not measured.
  * *Root cause:* In the search for six pairs of stripes, a third to two thirds of the refined edges
    lie in windows that the brackets rule out. In these excerpts that search is a small part of the
    whole, and every line pays for the comparison.
  * *Revisit criteria:* If this search takes a much larger share of the time, or if the brackets of a
    line come at no cost.

* **50% even-row sampling (`y % 2 == 0`, `mult = 2`) with lazy/deferred odd-row plateau checks.**
  * *Tried:* Four attempts to scan only even rows in the sampled pass of `scan_all4_q` and defer odd-row
    plateau verification to `has_possible_plateau_run` / `check_lazy_row_plateau` (both
    unconditionally and guarded behind `cb > 0 && !any_row_plateau && ub > 10`), or to elide SIMD
    `scan_odd_plat_slice_q`.
  * *Measured outcome:* Regressed textured clips across every iteration: `+1.8%` to `+2.5%` CPU in
    `has_possible_plateau_run`, `+3.16%` to `+3.20%` total cycles (`+400M` branch misses), `+20.6 core-s`
    net on the 9-minute suite (`cov.probe +27.3 s` vs `cov.scan -6.7 s`), and `+37%` to `+82%`
    `cov.probe` explosion when eliding SIMD `scan_odd_plat_slice_q`.
  * *Root cause:* `tile_q` is already 4.0 KiB L1D-hot for columns/diagonals; scanning all rows or
    fusing SIMD `scan_odd_plat_slice_q` in L1D costs `< 1%`, preserves `no_row_plateau` temporal
    caching, and avoids cold `4.15–8.3 MiB` second-pass reads over `plane_q`/`luminance`.
  * *Revisit criteria:* Only if `block_col_edge_ub` proves zero column crossings *before* scanning
    rows so zero odd-row plateau fallback ever runs.

* **Packed-lane sampled SIMD (`load_packed_row`, `pack_q`, compact stride-2 columns, half-width
  even-column SIMD) on baseline SSE2.**
  * *Tried:* Four variants packing active `1-of-2` columns and `2-of-3`/`1-of-3` diagonals into
    contiguous SIMD buffers (`pack_q`, `pack_col_*`, `scan_cols_step8_stride2_q`) to avoid masked
    lanes, then scattering bounds back.
  * *Measured outcome:* Consistently slower on baseline SSE2: `+14.5%` normalized `cov` regression
    (`load_packed_row`), `+7.0%` to `+8.8%` `cov` regression (`+15.5 core-s` on one 3-min clip for
    2-stage `pack_q`), `+7%` to `+18%` `cov.scan` (`pack_col_*`), and `+1.94%` `cov_scan` (stride-2
    columns).
  * *Root cause:* Without SSSE3 `PSHUFB` or AVX2 `vpgather`/256-bit permutes, non-contiguous `i16`
    gathers lower to scalar `movzwl`+`pinsrw` chains or multi-pass L1D shuffle/store-forwarding
    copies, costing more than the 1-cycle masked `pand` they eliminated, while packing doubled active
    lane density and raised how often three or more lanes of eight cross together.
  * *Revisit criteria:* Only on SSSE3/AVX2 targets, or if horizontal quantization emits
    pre-deinterleaved even/odd planes directly with zero extra pass.

* **L1I bloat and runtime checks inside `scan_row_slice_step8_core_q` (5-copy `SAMPLE`, runtime
  `preserve_existing`/`rb_hot` checks, outlined `dispatch_crossings_step8_q`, suffix edge-budget
  termination).**
  * *Tried:* Restored 5 `SAMPLE` monomorphizations (`~40 KiB` total, including `8.3 KiB` dense Cols),
    added runtime `init_lo[k] == i16::MIN` / `rb_hot` checks + `#[inline(never)] dispatch_crossings_step8_q`,
    and added 67-band suffix edge-budget group termination.
  * *Measured outcome:* 5-copy `SAMPLE` regressed `pat_cpu` by `+337 core-s` (`7,545 -> 7,882 core-s`)
    on the full 1080p film across every `cov` sub-phase; runtime checks + outlined dispatch regressed
    `pat_cpu` by `+15.4 core-s` on the 9-minute suite; suffix edge-budget regressed `cov.scan` by
    `+6%` to `+18%` (and forced `compact` rescans).
  * *Root cause:* Pushing `scan_q`'s hot scanning engine past the 32 KiB E-core L1I cache or adding
    runtime checks inside the ~600M-iteration `step8` loop causes systematic IPC loss.
  * *Revisit criteria:* Keep `scan_q`'s hot scanning engine `<= 28–32 KiB` L1I with zero extra
    runtime checks or function calls inside `step8`.

* **Growing `EdgeQ` past 8 bytes, coarsening `EdgeQ` to `u8`, embedding inline edges in `HotLaneQ`,
  or linked `EdgeChunk` arenas.**
  * *Tried:* Expanded `EdgeQ` from 8 B to 16 B (2-pixel lookahead or 6 local samples) and `Edge`
    from 16 B to 24 B; repacked 8 B `EdgeQ` to four `u8` (`1 cd/m²`) samples; embedded `[EdgeQ; 14]`
    inline inside `HotLaneQ` (`128 B`, `3.2×` stride) or added `w_span`/`p_span` (`48 B`); and
    replaced per-lane `Vec<EdgeQ>` with a 64 B linked `EdgeChunk` arena.
  * *Measured outcome:* 16 B `EdgeQ` regressed cycles across all tested clips (`+6.8B` to `+26.8B`
    cycles, `+130` to `+325 MiB` RSS); `u8` `EdgeQ` regressed cycles by `+6.5%` to `+10.8%` (`+753M`
    to `+1.97B` branch misses); 128 B `HotLaneQ` regressed `cov.scan` `+6.3%` and `cov.probe`
    `+8%` to `+15.6%` (`+44 core-s` on the mini-suite); linked `EdgeChunk` regressed `pat_cpu`
    `+3.01%` (`cov.full +8.85%`, `compact +3.87%`, `+2.60%` wall).
  * *Root cause:* Every crossing on ~9,000 lanes across 24 threads writes an `EdgeQ` record even
    when the lane never reaches probing, so doubling `EdgeQ` or tripling `HotLaneQ` thrashes L1D/L2;
    `u8` quantization widened uncertainty `256×` and added `t_cross` boundary branches; linked chunks
    paid repeated gather copies on multi-probed candidate lanes.
  * *Revisit criteria:* Keep `EdgeQ` at 8 bytes (`i16` `1/256 cd/m²`) and `HotLaneQ` compact; any
    inline edge slab must live in a separate indexed side-array, not inside `HotLaneQ` or a linked
    list.

* **Other passes for the edges of eight lines (`find_crossings_step8_q`).** Two other passes, and a
  copy of the present one for rule sets without a bright limit, are described with their figures under
  [The edges of eight lines are found without a branch](#the-edges-of-eight-lines-are-found-without-a-branch).
  * *Revisit criteria:* The copy, when a compiler builds it with vector instructions.

* **Other forms of a recorded edge.**
  * *Tried:* On 2027-01-01, four forms in trial builds instead of the 8 bytes with position and the values before and
    after: 8 bytes with the positions of the neighbouring extremes, 8 bytes with four 8-bit values, 10 bytes with two
    more values, and lists for each direction whose edges get their refined place written back in an extra pass.
  * *Measured outcome:* 5.5 to 7.2% more user time on three passages of the 1080p *Dominion* with the first, 10.1%
    more in the first pass of three others with the second. The third gained 1.4 to 1.7% on two passages and lost 0.7
    to 1.3% on two others with 40 MiB more. The fourth cost 37 core-s on a 180-second passage.
  * *Root cause:* The values before and after settle most midpoints without reading the picture, so losing their
    precision costs reads from memory. More state for each lane costs every strip, also in frames that are never
    probed. 10 bytes need more memory and an extra step to compute an address.
  * *Revisit criteria:* Only forms that keep the two 16-bit values, stay at 8 bytes and add nothing to the scan.

* **Edge lists in chunks of 7, 8 or 15 from one slab, and lists that start empty.**
  * *Tried:* On 2027-01-01 several forms of one memory slab for the edge lists of all lanes, in place of a vector for
    each, and vectors that allocate nothing before the first edge.
  * *Measured outcome:* Chunks of 64 bytes used 39 to 44 MiB more than chunks of 128 bytes and were 2.4 to 2.9% slower
    in `pattern_speed`. A copy of all lists in one piece cost 9 to 18% in it. Empty vectors raised the peak of
    `film_speed` by 117 MB. Chunks of 128 bytes that are read in place saved 114 to 360 MiB on three passages of the
    1080p *Dominion* and were not slower.
  * *Root cause:* Short chunks spend more on links, and a second copy of the lists writes everything twice. A vector
    that starts empty grows more often.
  * *Revisit criteria:* Look at this form first when the edge lists need less memory.

* **Four directions in parallel, or a larger program for the scan.**
  * *Tried:* On 2027-01-01 a frame's four directions were scanned on four threads. In other builds the scan was copied
    for frames without dark stripes, a test of 32 pixels stood before the one for 16, and a range kept in registers
    skipped quiet chunks.
  * *Measured outcome:* Four threads for a frame used 138 to 715 MiB more and 14 s more system time on passages of the
    1080p *Dominion*. The copies made text-like patterns 5.9% slower. The two tests gained nothing or cost up to 0.9%.
  * *Root cause:* The strip of 8 rows is in the first cache for all four directions at once, and four passes read it
    from memory four times. Code above 32 KiB leaves the first instruction cache. Film grain passes nearly every quick
    test.
  * *Revisit criteria:* Parallel work by strips of rows, not by direction, and only while threads are idle.

#### Probing, bucketing and upper-bound tightening

* **Eager/two-pass window bracket pre-filters, monotonic left-to-right pre-filters, wide-bracket-first
  refinement, and aggressive nested bracket inlining.**
  * *Tried:* Nine variants attempting to reject probe windows before touching `plane`/`plane_q`:
    Stage-0 interval bounds, eager pre-computed `[lo_at, hi_at]`, linear and Boyer-Moore
    `prefilter_candidate_span_q`, window-wide cached brackets + telescoping sums (`window_zero_load_fail_q`),
    post-`end_w` pre-walk zero-load scans, monotonic left-to-right `zero_ok_end`, outlined
    `probe_window_two_pass_q` / `bracket_window_reject_q` / two-phase `probe_window_q`, 3-tier
    Boyer-Moore with wide-bracket-first refinement, and aggressive nested inlining of bracket/step
    helpers.
  * *Measured outcome:* Every single variant regressed: `+3.1%` to `+5.1%` cycles (`prefilter_*`),
    `+3.8B` to `+9.8B` cycles / `+436M` branch misses (`window_zero_load_fail_q`), `+20%` to `+31%`
    `cov.probe` (`probe_window_two_pass_q` / `bracket_window_reject_q`), `+11.8%` to `+22%` `pat_cpu`
    (`probe_window_q`), `+7.88%` CPU (`3-tier` + wide-bracket-first), and `+24B` to `+50B`
    instructions (cached brackets / nested inlining).
  * *Root cause:* The inline single-pass right-to-left Boyer-Moore loop already rejects most noise
    windows on its very first step (`k = end_w`) with zero call overhead and sublinear `w_len` jumps.
    Left-to-right or eager pre-passes destroy sublinear skipping, two-pass sweeps double work on
    surviving/striped windows, and inlining bloats `probe_and_collect_*` past L1I (`14.7 -> 23.3 KiB`).
  * *Revisit criteria:* Keep the compact single-pass inline right-to-left Boyer-Moore prober intact;
    never add eager pre-bucket sweeps or two-pass window helpers.
  * *Since then:* Comparing many brackets at once in vectors made the search along a line faster in a
    timing program, see "Comparing the brackets of up to 64 edges at once" below.

* **Fewer or earlier reads while looking for the exact place of an edge.**
  * *Counted and timed, not built:* The search checks whether two neighbouring periods fit, and for that
    `refine_for_probe_on` reads the picture for one edge after the other, until all four have their exact
    place or the check fails. Here a step is one such check of two periods, and a lookup is one call for
    one edge. On ten one-minute passages of a feature film in HD, the lookups take 146 core-seconds, two
    thirds of it in this function. Scaled by the processor time of the whole check, that is about 1,500 on
    the whole film. More than half of its samples lie right
    behind a read. A throwaway program with all six rule sets counted 2,317 million lookups. Beside the
    search it repeated every 32nd line in other orders. Another one timed the last three rows of the
    table on seven of the passages, each on a random fifth of the blocks of 64 lines in the same run. The
    unchanged search ran on two fifths, and its two times were within 0.1% of each other. The early reads
    were on columns and diagonals only, rows stayed as they are. The first three rows cover the search
    alone, 63% of all lookups, without the drawing of the map. The last three rows include the drawing.

    | Order | Lookups | Steps | Time of the search along a line |
    | --- | ---: | ---: | ---: |
    | Stop once every place that is still possible passes | 93.1% | 100% | not timed |
    | Try one more step without a read before the first read | 93.8% | 170% | not timed |
    | Try two more steps without a read | 89.5% | 189% | not timed |
    | Start the first reads of the four edges early | 100% | 100% | 104.4% |
    | The first reads of the next two edges as well | 100% | 100% | 108.6% |
    | The first read of every edge of the line at its start | 100% | 100% | 111.1% |

  * *Outcome:* The first order saves about 100 core-seconds of the film, before the cost of asking the
    question in 1,467 million steps. That assumes the same share in the drawing and an average cost per
    lookup. In the next two, by estimate, the added checks cost more than the lookups they save. The two
    trials also settled on other steps of the line on 0.2% and 1.1% of the lines, so they would first need
    a fix. The early reads are slower on every passage.
  * *Root cause:* 76% of the steps that need a lookup pass, and most need their exact places for that. Only
    0.8% of the lookups ask for an edge again. Of the steps that need a lookup and fail, 82% could do so
    after one. Today these take 1.4 on average, so starting with the right edge saves about 5% of all
    lookups. Why the early reads don't help was not measured.
  * *Revisit criteria:* Lines or frames that need no search at all. 24% of the lookups draw the map
    with its weaker chains, and 44% are on lines where no run of stripes is found in the end.

* **Comparing the brackets of up to 64 edges at once before a line is searched.**
  * *Tried:* The places that an edge can still have, its bracket, are known without a lookup in the
    picture. Before the probes of a line, vectors compared the brackets of its next 16, 32, 48 or 64
    edges, and the search went only to places where no bracket breaks a step. The runs of stripes it
    finds stay the same. The nine variants in "Eager/two-pass window bracket pre-filters" above are
    earlier attempts at the same aim. An earlier version that always compared 64 edges is in the entry "A
    comparison of the brackets of a whole line before the window search" of
    [#1115](https://github.com/martinfrancois/seizurecheck/pull/1115).
  * *Measured in a timing program:* It drew the way of searching at random for each block of 64 lines, on
    ten one-minute passages of a feature film in HD with all six rule sets. The search along a line took
    90.0% of the time it takes today (84.4% to 94.3% by passage). That is about 18 of 181 core-seconds,
    or 1.0% of the whole program. Lookups per edge fell from 0.288 to 0.218. The drawing of the map took
    the same time.
  * *Measured in the whole program, on the passages:* Each block is one passage run as base, new, new,
    base on processors reserved for it. In the second ten blocks of the run with 16 threads the order was
    new, base, base, new. The change is that of the two new runs together:

    | Run | Blocks | Processor time, mean (standard error) | Median | Elapsed time, mean (standard error) | Median |
    | --- | ---: | ---: | ---: | ---: | ---: |
    | 16 threads, 16 processors | 20 | +0.03% (0.53%) | -0.72% | +0.06% (0.66%) | -0.47% |
    | 4 threads, 4 processors | 10 | +0.71% (1.09%) | -0.32% | +0.75% (1.13%) | -0.26% |

    In the first run three blocks took 2.6% to 6.4% more processor time. In the second, the block of the
    first passage took 10.40% more. Another job used nearly eight processors of the machine for one minute,
    during about 50 seconds of its first new run and 10 seconds of its second. Whether that explains the
    whole difference was not measured. The block counts, because no block was to be left out after its
    result was known. The other nine lie between -1.15% and +0.94%. Their mean is -0.37% (0.21%) and their
    median -0.53%. Both were worked out only afterwards and don't count for the rule. The peak memory in the
    second run changed by +0.15% (0.20%).
  * *Measured in the whole program, on public clips:* Five clips ran on hosted machines with 4 threads and
    a 12 GB allowance, 17 pairs each. Two more were planned, but their download failed, so they have no
    times:

    | Clip | Processor time, mean | Standard error |
    | --- | ---: | ---: |
    | `tears-of-steel-credits-crawl` | -3.04% | 0.11% |
    | `big-buck-bunny-fast-cuts` | -1.31% | 0.21% |
    | `big-buck-bunny-fade-to-black` | -0.28% | 0.08% |
    | `tears-of-steel-street-pan` | -0.16% | 0.08% |
    | `sintel-cave-dark` | +0.16% | 0.11% |

    The reports of both programs were the same on all of these clips and passages.
  * *Outcome:* Not taken. The rule was set before the run with 4 threads: the mean and the median of the
    processor time at least 0.4% lower, and the mean at least two standard errors from zero. The run misses
    it, also without that block. The rule allowed a second round of ten blocks, because the standard error
    was above 0.25%. It was not run. It would have needed a mean of about -1.5% to bring both rounds to
    -0.4%, and about -3.6% to bring them two standard errors from zero as well.
  * *Root cause:* The search along a line is about a tenth of the program on the passages, so a tenth less
    there is only 1.0% of the whole. Why the passages show less than that is not known. The runs vary too
    much to rule out a small gain. The time of each function in the whole program was not sampled. The
    timing program named the processor's instructions directly, and the code written for the program uses the
    crate `wide`.
  * *Revisit criteria:* When the search along a line takes a much larger share of the time, or with a steadier
    measurement or samples by function that show at least 0.4% less processor time in the whole program. The tag
    `research/window-brackets` preserves the code with its proof and tests. The measured program had the same code
    except for tests, comments and a check at compile time. Its base was
    [state 5](#states-of-the-code-between-070-and-100) with
    [#1172](https://github.com/martinfrancois/seizurecheck/pull/1172) and the crate `wide`.

* **Uncapping `eval_pre_probe_tile_bound`, upfront per-line edge-cluster UB, mid-probe `#3B`, and
  `full_spx_val` temporal caching.**
  * *Tried:* Raised `eval_pre_probe_tile_bound` cap from `600` to `1,536`/`2,400`/`4,096` lines;
    replaced O(1) `strong_line_ub` with `strong_line_ub_span` / `bracket_feasible_span_q` /
    clustered `strong_line_ub_edges_q`; invoked `#3B` mid-probe before Buckets 4 & 5; and cached
    per-group `full_spx_val` across `cov.full` checkpoints.
  * *Measured outcome:* Regressed `cov.full` by `+17%` to `+69%` and `pat_cpu` by `+7.1` to
    `+33.1 core-s` across excerpt suites; mid-probe `#3B` regressed `cov_probe/comp/full` by
    `+0.85%` to `+2.5%` for `+1,662` LOC; `full_spx_val` regressed `cov.full` on all 4 slices of the
    9-minute suite.
  * *Root cause:* On dense frames that exceed `25%` anyway, depositing thousands of lines into tile
    bounds or dereferencing heap `lane.edges` on unprobed lines adds heavy L1D/L2 misses before
    early-busting; H.264 grain invalidates `16×16` blocks over 11-frame checkpoint intervals.
  * *Revisit criteria:* Keep `strong_line_ub` O(1) zero-load ALU and keep `#3B` strictly pre-probe
    at `<= 600` candidate lines.

* **Another quarter of the lines before the last one, and all lines at once where the half has many
  candidates.**
  * *Counted, not built:* On ten passages of a feature film (15,174 frames, all six rule sets, 631
    core-seconds of stripe search) half of the lines wasn't enough in 5,292 of 26,097 searches. (a)
    A tighter bound after another quarter of the lines settles 1,886 of these. (b) Whether to read
    all lines at once was decided by the number of candidates in the half, before they are probed.
  * *Outcome:* (a) saves at most 13.2 core-seconds (2.1%), before the cost of a third pass. 112 of
    its 1,886 searches need no further line, only the tighter bound. (b) saves at most 5.6 (0.9%):
    the best threshold catches 37% of the searches that need all lines, and 544 that don't.
  * *Root cause:* (a) The searches it settles are the cheap ones, which need no map. (b) Busy frames
    have many candidates whether they hold patterns or not.
  * *Revisited:* What the frame before needed is such a sign, so (b) is built with it
    ([ADR 0700](adr/0700-a-search-reads-every-line-at-once-where-the-frame-before-needed-them.md)).
    (a) stays rejected.

* **The sample after an edge kept with the edge.**
  * *Built and measured:* To find the exact place of an edge, the search often reads the picture
    again. The sample after the edge would settle 40.7% of these lookups. So the 8 bytes of an edge
    held the samples before it, at it and after it, in ten bits each. Reports were the same.
  * *Outcome:* 1.6% to 1.9% more instructions of the whole command on three clips (all six rule sets, 4
    threads, Valgrind). On four passages of a feature film the processor time was 816 core-seconds
    with it and 815 without.
  * *Root cause:* Not measured apart. Packing costs something at every edge, and only the edges that
    are looked up gain. The equal time shows that the saved reads were no long waits for memory.
  * *Revisit criteria:* When far fewer edges are kept that nobody looks up.

* **The missing lines only through the tiles that are still open.**
  * *Counted, not built:* Where half of the lines isn't enough, the search would read the others
    only beside the tiles that can still change the result, and stop once a bound shows that the
    area stays under the limit. Counted on the same ten passages. In 5,292 searches the other lines
    and the map after them take 203 core-seconds. The bound was timed in a separate program at 1.7
    ms for a 1080p frame, without drawing the bit planes it needs, so a real one costs more.
  * *Outcome:* Without any cost, at most 43 core-seconds can be saved with whole lines, and 69 with
    only the parts inside the tiles. The other searches need the exact area for the report, or don't
    settle. The table shows what is left with the cost of the bound, by the width over which the
    lines are read. A rule chooses how many tiles to open. It was fitted on nine passages and
    applied to the tenth. The lower figure of a range reads parts of lines again where the rule
    fails, the higher one doesn't. The count takes for granted that the bound can prove every area
    that stays under the limit, so the figures are rather too high.

    | Width | Bound | Core-seconds saved |
    | --- | ---: | ---: |
    | Only the tiles | 1.7 ms | 20 to 28 |
    | Only the tiles | 2.2 ms | 13 to 21 |
    | Twice the tiles | 1.7 ms | 9 to 12 |
    | Twice the tiles | 2.2 ms | 6 to 7 |
    | Three times the tiles | 1.7 ms | 2 at most, or a loss |
    | Whole lines | 1.5 ms | 7 |
    | Whole lines | 2 ms | 0 |

  * *Root cause:* A chain usually can't be recognised inside one tile of 16 pixels, so the lines
    have to be read beside it too, and the bound uses up much of what is saved. The width that is
    needed was not measured. At twice the tiles less than 2% of the search is saved.
  * *Revisit criteria:* If the bound takes well under 1 ms at 1080p, or if a measurement shows that
    hardly more than the tiles themselves has to be read.

* **Reordering `'bucket_probe_q` / `'bucket_all4` away from descending-edge-count-first.**
  * *Tried:* Replaced descending-edge-count buckets with 4 spatial-order buckets, cheap-first order,
    or 16-line band-averaged buckets.
  * *Measured outcome:* Spatial/cheap-first regressed `cov` by `+2.8` to `+3.2 core-s` on dense
    clips; band-averaged bucketing regressed `cov.full` by `+79.1%` (`+44.7 core-s`, `+8.03%` wall).
  * *Root cause:* Probing highest-edge-count lines first busts `> 25%` in the first ~20 lines on
    dense frames, skipping hundreds of line probes.
  * *Revisit criteria:* Never move away from descending-edge-count-first on frames that may bust.

* **Sorted `1.5×` diagonal interval-union deposit, active-tile-masked `complement_q`, 3-mask
  diagonal tile unions, `adaptive_full`, and `force_unsampled_for_empty_proof`.**
  * *Tried:* (a) Per-diagonal interval projection + sort/merge (`1.5×` bound) + dilated active-tile
    masking on busted-sampled frames; (b) 3-mask (`M_acr`/`M_aln`) diagonal tile union (`3 × 256 KiB`
    per worker); (c) `adaptive_full` flipping `prefer_full = true` on `K = 20` checkpoints; (d)
    forcing `allow_sampled = false` after 240 frames without a restart.
  * *Measured outcome:* (a) `+14.8 core-s` `cov` regression on dense excerpts; (b) `+6%` to `+20%`
    `cov` regression (`+7.5%` to `+25%` `pat_cpu`); (c) exploded `cov.full` `3–4×` (`+15.4 core-s`
    net on one 3-min clip); (d) multiplied full scans `2.2–2.6×` (`+80 core-s` on 9-min, ~`+1,100
    core-s` on full film) for **zero** additional restarts.
  * *Root cause:* Sorting projected intervals and tripling tile-mask footprints cost more than tighter
    bounds saved; dilated active-tile masks activate most tiles on busy video; `adaptive_full`
    conflated mandatory checkpoints with sampled busts; and textured scenes without restarts have
    genuine edges on nearly every frame.
  * *Revisit criteria:* Only revisit `1.5×` diagonal tightening with a zero-sort O(1) bitset, active
    masking only when `< 35%` of tiles are active, and `adaptive_full` only on `>= 2` consecutive
    actual sampled busts.

* **An early end of a probe at its middle.**
  * *Tried:* On 2027-01-01 a probe looked at the middle of a wide step before it walked along it, always or only for
    gaps of 16 pixels and more. Another build refined the wider side first and stopped when the middle ruled the edge
    out.
  * *Measured outcome:* 14.6% more time in the walks on a 180-second passage of the 1080p *Dominion*, and 3.4 s more
    in two functions with the other build.
  * *Root cause:* The value in the middle is another read from memory that no prefetch sees coming. An edge that was
    not refined has to be refined by a later step.
  * *Revisit criteria:* When the columns and diagonals lie in tiles that fit the first cache.

* **The bounds of one photometric model rule out the other, line by line.**
  * *Tried:* On 2027-01-01 the scan for BT.1886 kept for each line what the one for Ofcom's table could still find. To
    do so it read the unsampled odd rows too.
  * *Measured outcome:* 8.7% more user time on one one-minute passage of the 1080p *Dominion*, 46 to 57 MiB more on
    two others, and no gain elsewhere.
  * *Root cause:* Reading the odd rows doubles the traffic of the sampled pass. In film more than half of the blocks
    have enough contrast, so few frames are ruled out.
  * *Revisit criteria:* When it costs the first scan nothing.

* **Skipping whole lines that changed little since the last frame.**
  * *Tried:* On 2027-01-01 the largest change of each block of 16 by 16 pixels was measured over 250 frames each of
    three passages of the 1080p *Dominion*.
  * *Measured outcome:* 41 to 68% of the blocks changed by 8 steps or less, but only 0.1 to 13.2% of the groups of
    lines did. Not built.
  * *Root cause:* A row crosses 120 blocks, and one that moves is enough.
  * *Revisit criteria:* For parts of a line, or for recordings of a screen.

#### Compaction and detailed frame-map construction

* **Keeping the places of the strong chains from the search for the drawing of the planes.**
  * *Counted, not built:* The search finds a chain with enough pairs, a strong one, and the drawing
    then looks for it again. On three cuts of a feature film (two of them busy, 196 core-seconds of
    search) drawing the strong chains took 19.4 core-seconds:

    | What was drawn | Core-seconds |
    | --- | ---: |
    | Lines whose strong chains the search had found | 2.2 |
    | Lines that the search never read, because it stops once the area is over the limit | 5.1 |
    | Lines of very full frames, where strong and weak chains are drawn in one pass | 10.4 |
    | Everything else | 1.7 |

  * *Outcome:* At most 2.2 core-seconds (1%) could be saved, before the cost of keeping the places.
  * *Root cause:* Drawing costs most where the search stopped early or never ran.
  * *Revisit criteria:* If the search ever reads all lines of the frames that are over the limit.

* **Drawing the weak chains only in the tiles that stay.**
  * *Tried:* The weak chains, those with too few pairs to be a pattern, only show whether a tile is
    a checkerboard. They are drawn in every tile with stripes once all stripes together are over the
    area limit. The trial (#1086) ran the tests of each tile on the strong chains first, and drew
    the weak ones only where the tile stayed.
  * *Outcome:* Reports the same on nine clips, and no gain shown. Two sampling profiles of each
    program on passages of one minute of a feature film, 1080p with 6 threads: on a busy passage the
    pattern search took 351 and 363 core-seconds before, 357 and 347 in the trial, on a calm one 46
    and 39 before, 44 and 40 in the trial. Two profiles of the same program differ by more than the
    means of the two programs do. In both pairs the tests of the tiles took about 7.5 core-seconds
    more on the busy passage, and counting the fine pixels, which the program does today outside the
    frames drawn in one pass, 3.9 less.
  * *Root cause:* The trial tests a tile up to three times: before the weak chains, after them and
    for the map. That uses up about what the drawing and the counting save.
  * *Revisit criteria:* If the map can take over the first tests of a tile.

* **The fast tile test before the weak chains too.**
  * *Tried:* `compact_tile_is_coherent` tells whether the strong chains of a tile hold together, one
    pixel at a time. The test of 16 pixels at once gives the same answer, so the function took that
    one for the tiles inside the frame.
  * *Outcome:* Nothing. In the full parallel pass, with 4 threads and six runs each, two excerpts of
    *Tears of Steel* took +0.9% and +0.7% processor time, and two generated clips with irregular bars
    0.0% and -0.1%. The first 36 frames of the excerpts took 0.005% and 0.003% fewer instructions.
    Reports were the same with 1, 4 and 24 threads. No feature film was measured.
  * *Root cause:* These clips hardly use the function, as the instructions show. Where the frame before
    needed its map, all chains are drawn in one pass, and nothing asks this function.
  * *Revisit criteria:* If a profile shows a large share of the time in this function.

* **The exact area only for the frames of a run that can be its largest.**
  * *Tried:* In a run of frames whose uncounted patterns are over the limit, the report needs the
    largest area alone. Without the weak chains, the strong ones already bound that area from above
    and below. The trial left out the rest of the map where the upper bound was no larger than the
    area of an earlier frame of the run. The analysis checked that again in frame order and would
    have searched the frame anew where it didn't hold.
  * *Outcome:* Two generated clips of 192 frames at 1080p, with irregular bars over an area that
    rises and falls. Six runs each with 4 threads, all six rule sets, on hosted runners. The base
    already draws the map at once where the frame before needed one:

    | Pass | Frames over the limit left out | User time before | In the trial | Peak before | In the trial |
    | --- | ---: | ---: | ---: | ---: | ---: |
    | Full parallel pass, `--memory 17GB` | 36 of 155 | 45.6 s | 47.6 s | 2.64 GB | 2.67 GB |
    | Full parallel pass, `--memory 17GB` | 79 of 154 | 48.1 s | 46.2 s | 2.42 GB | 2.42 GB |
    | Small parallel pass, `--memory 6GB` | 36 of 155 | 49.7 s | 51.9 s | 1.63 GB | 1.63 GB |
    | Small parallel pass, `--memory 6GB` | 79 of 154 | 52.4 s | 49.5 s | 1.28 GB | 1.51 GB |

    The two passes ran on different processors, so compare times only within a row. Reports were the
    same with 1, 4 and 24 threads. No frame had to be searched anew with 4 or 24. In the full pass
    with 24 threads, 34 and 70 to 75 frames were left out for both photometric models. In the second
    clip, a frame left out saved 12 ms (full pass) for each of the two models. A feature film has
    about 3,300 such searches, both models together. At that rate, leaving out every one would save
    about 40 core-seconds, and half of them about 20. The trial never ran on that film. An earlier
    count put the most that could be saved at 28.9 of 631 core-seconds on ten of its passages, but
    with the code from before it drew such maps at once.
  * *Root cause:* A frame of such a run gets its strong and weak chains in one pass, where the weak
    ones cost little more. The bound needs a pass of its own and a test of each tile. Where it fails,
    the map tests the tiles again.
  * *Revisit criteria:* If the map can take over the tile tests of the bound, and most of the time of
    a film goes into such runs.

* **Splitting `single_pass_all` / `direct_all` DR/DL into 2-pass `StrongOnly` -> `WeakMasked`,
  4-stage sequential tile-scanning cascades, `exceeds(2 * sampled_lb)` handoff, `count_tile_fine_pixels`,
  and `rm_q_covers_crit_for_clone`.**
  * *Tried:* Five attempts to replace single-pass `AllWithFineMask` on dense `direct_all` frames
    with `StrongOnly` -> `WeakOnlyMasked`/`WeakMasked` cascades (including 4-stage sequential
    `Rows -> Cols -> DR -> DL` per-tile scans), lowering the direct-to-compact handoff to
    `exceeds(2 * sampled_lb)`, exact `count_tile_fine_pixels` summing, and `rm_q_covers_crit_for_clone`
    scanning for ITU->NHK `pair_clone`.
  * *Measured outcome:* Every split regressed `compact` on dense scenes: `+67 core-s` (plus
    checkerboard parity bug from `WeakOnlyMasked` `seg_hits` resetting `previous_pairs`), `+20%`
    normalized (`s1` jumped `17.3 -> 27.9 s`), `+2.6%` to `+38%` (`direct_all = false`), `+9.70%`
    (`+16.3 core-s`), `+10.53%` (`+16.6 core-s`, `+3.75%` wall for 4-stage tile scans);
    `count_tile_fine_pixels` scanned 2.27M tiles for `0` pruned tiles (`2.96 s` waste);
    `rm_q_covers_crit_for_clone` added `+35 core-s` outside `compact` for 1 extra clone.
  * *Root cause:* `direct_all` only fires on already-dense frames where surviving fine tiles still
    intersect ~70% of diagonals; splitting pays two edge passes, turns write-only weak fills into
    read-modify-write loops (`if target[p] < 32768`), and re-enables Stage-1 diagonal backfill.
  * *Revisit criteria:* Keep 1-pass `AllWithFineMask` fused across all 4 directions when
    `single_pass_all == true`, and keep `probe_and_write_compact_chains_q <= 3 KiB`. Outside of these
    frames the program does count with `count_tile_fine_pixels` before it draws the weak chains.

* **Dirty-span/dirty-tile scatter-clearing, per-sample `cur_col / tile_side` tracking, and `w_len = 1`
  Boyer-Moore probing in `Chains::detailed`.**
  * *Tried:* (a) Tracking `strong_tiles` via `cur_col / tile_side` inside `StagedLines::read_band_direct`;
    (b) replacing contiguous vector `memset` in `Detailed::read` and `compact_planes` with dirty-run
    scatter-clearing (`DetailedBandScratch`, `compact_dirty`, `compact_dirty_bands`, `line_wrote`);
    (c) switching `Chains::detailed` to `lum_q` + `w_len = 1` Boyer-Moore `probe_and_write_chains_span_q`
    (with `% width` in diagonal loops).
  * *Measured outcome:* (a) `build_detailed` rose `2.0% -> 2.93%` (exceeding `-0.4%` saved in
    `read_all`); (b) `+16.3B` instructions (`+0.61%` cycles) in `build_detailed` and bloated
    `compact_planes_impl` `55.5 -> 62.6 KiB` L1I while saving only `240 ms` in `clr`; (c) regressed
    replay `+15–25%` and roll `+14–17%`.
  * *Root cause:* Frames entering `build_detailed`/`compact` have dense stripes where contiguous
    vector `memset` beats strided scatter-clearing; per-sample integer division/modulo is expensive;
    and at `LEAST_PAIRS = 2`, `w_len = 1` gives zero Boyer-Moore skipping while paying backward-sync
    + strided refinement overhead.
  * *Revisit criteria:* Only revisit scatter-clearing if the 2D `ChainSample` raster is replaced by
    sparse per-band lists; never run Boyer-Moore probing at `w_len = 1`.

### Pattern replay and parallel orchestration

* **Single-threaded `compact_planes` witnessing and speculative parallel witnessing / 28-chunk
  per-frame `parallel_compact_planes_q`.**
  * *Tried:* (a) Single-threaded `scan_q + compact_planes` inside `witness_frame` / `roll_phase_parts`;
    (b) speculative 13-frame parallel gap-reset witnessing, 16-frame forward parallel witness bursts,
    and stride-12 forward pre-witnessing; (c) 28-chunk `parallel_compact_planes_q` splitting DR/DL
    into 6+6 chunks with per-call `FastRowMajorQ` scratch.
  * *Measured outcome:* (a) Saved `-112` to `-192 core-s` CPU on the 9-minute suite, **but regressed
    wall time `2.9×` on `on_frame` (`4.5 -> 13.1 s`) and `93.1 -> 133.9 s` on the 6-minute suite**;
    (b) 16-frame speculative bursts exploded 9-minute CPU by `+681 core-s` (`+3.2 GiB` RSS);
    speculative gap-reset regressed `on_frame` `4.58 -> 6.66 s`; stride-12 pre-witnessing regressed
    wall `93.1 -> 99.0 s` (`+600–950 MiB` RSS); (c) 28-chunk `parallel_compact_planes_q` regressed
    9-minute CPU by `+112.7 core-s` (`+9.3 s` wall).
  * *Root cause:* Single-threaded witnessing serialized `on_frame`/`bands.join` while 23 cores idled;
    speculative bursts witnessed frames that `held(gap)` or early abort skipped anyway and allocated
    hundreds of MiB of cold scratch; splitting DR/DL into 6+6 chunks quantized the 8 MB frame `12×`
    per call and churned `~120 MB` of `FastRowMajorQ` per frame.
  * *Revisit criteria:* Parallelize witnessing only across non-speculative frames (or within a frame
    with a small reused scratch pool without re-quantizing diagonals or zero-filling 16 MiB planes).

* **Proactive `roll_phase_core`, serial 1-thread replay of long (`> 400`-frame) stretches, shorter
  trial tier `(180, 96)`, and lowering `allow_mid_trial` minimum gap (`500 -> 260` frames).**
  * *Tried:* Left `roll_phase_core` active when `active_stretch.is_none()` and routed long stretches
    through 1-thread `AsyncWindowReplay`; added a `(180, 96)` medium-stretch trial tier; and lowered
    `allow_mid_trial` minimum gap from `500` to `260` frames.
  * *Measured outcome:* Proactive rolling exploded `roll_f` `14×` (`4,774 -> 67,613` frames,
    `324.4 core-s`) and 1-thread `AsyncWindowReplay` stalled Pass 1 in `win_wait = 266.0 s` (`+64 s`
    wall on the full film); `(180, 96)` trials failed `check_trial` and increased replayed frames by
    `+65%` to `+68%`; lowering `allow_mid_trial` to `260` hit a live mid-gap NHK `uncounted_pattern`,
    replaying a long stretch `3×` and blowing its worker wall from `101.3 s` to `346.6 s` (`+110 s`
    full-film wall).
  * *Root cause:* Rolling checkpoints without an active stretch wastes work on clean scenes; long
    stretches must defer to multi-worker post-Pass-1 replay rather than starving 24 Pass-1 cores;
    and shorter gaps/trials frequently fail convergence, paying `trial + full_stretch`.
  * *Revisit criteria:* Never roll when `active_stretch.is_none()`; keep `AsyncWindowReplay` for
    short stretches (`<= 400` frames); keep `allow_mid_trial >= 500` frames unless a cheap backward
    probe first proves `>= 150` pattern-free frames for every detector.

* **A late start inside a gap of 100 to 500 frames, and a lead-in of 132 frames for every stretch.**
  * *Tried:* Nothing was built. A trace of the whole 1080p *Dominion* under all six rule sets
    (0.7.0 with later repairs, 24 threads) counted for each stretch the frames measured in detail, the
    frames whose result was needed, and the gaps between them.
  * *Measured outcome:* The replay took 7.4% of the processor time: 12 stretches, 5,893 frames each
    measured once, 649 of them needed. All 8 late starts that the replay already tries held.
    Only one stretch had gaps, of 392 and 313 frames, so a late start inside gaps could save at most
    0.5% of the whole run.
    The start 132 frames before the first open frame was skipped or absent on 11 of the 12 stretches,
    so the 3.9% that such a lead-in would save everywhere can't be reached.
  * *Root cause:* On those 11 stretches the frames just before the first open frame already show patterns,
    so a start only 132 frames earlier has no settled history. A single 20-second piece with a gap of
    436 frames had made the gaps look dearer than they are over the film.
  * *Revisit criteria:* Only for a video where many stretches have gaps of more than about 300 frames,
    and only as a trial that must pass `history_settled_before`, never as a fixed distance.

* **Keeping the stripe search of the first pass for the replay.**
  * *Tried:* Nothing was built. The replay searches the stripes of its frames again, which took 3.3% of the
    processor time of the whole 1080p *Dominion* under all six rule sets. A trace of two passages of about
    20 seconds counted what a kept search would hold: 12 bytes for each run of stripes and 8 for each of its
    edges, for the three searches a frame needs.
  * *Measured outcome:* 2.0 MB a frame for the median frame of a passage full of stripes, and up to 2.9 MB for
    a single search. 0.3 MB for the median frame of a passage with fewer.
  * *Root cause:* Which frames the replay needs is known only after the first pass, so the search of every frame
    with stripes would have to wait until then. A bit for each tile and direction takes only 12 kB a frame, but in
    the first passage 56% to 71% of the tiles have stripes, so it would leave most of the search to be done.
  * *Revisit criteria:* Only if the first pass can tell which frames the replay will need.

* **Static sub-pool thread partitioning for replay (`4 × 6t`, `2 × 12t` cap, disjoint `P2`/`P1`
  `6+18`/`4+8` sub-pools, and flattening `Chains::detailed`).**
  * *Tried:* Isolated `4 × 6t` replay pools; capped replay workers at `2 × 12t`; split replay's
    `step_bands.join(P2, P1)` into disjoint `(p2_bands, p1_bands)` sub-pools (`6+18`, `4+8`); and
    flattened nested Rayon inside `Chains::detailed`.
  * *Measured outcome:* `4 × 6t` took `142.2 s` on full-film Ofcom replay due to a 6-thread
    straggler; `2 × 12t` added `+468 core-s` (`+14.0 s` wall) on full-film all-six replay; disjoint
    `(p2, p1)` sub-pools regressed replay stretch wall by `+12.53%` (`+5.62 s` suite wall, `-1.85`
    effective cores); flattening `Chains::detailed` slowed dense stretches.
  * *Root cause:* Static partitions strand cores whenever one stretch or the 3-detector `P2` stage
    cannot saturate its dedicated threads, while 12-thread per-frame barriers are ~22% less
    core-efficient than 6-thread workers when decode-heavy stretches run alongside.
  * *Revisit criteria:* Keep unified Rayon pools, and give one stretch more threads only when it
    dominates.
    [ADR 0685](adr/0685-bound-pass1-pattern-workers-and-replay-concurrency-for-second-memory-halving.md)
    caps replay at 3 workers to save memory, with 4-frame batches then and 2-frame batches today. Two workers cost time with
    6-frame batches too: see [Workers and batches of the replay](#workers-and-batches-of-the-replay).
    With rule sets of both photometric models, such as all six, 8-bit SDR video and 3 workers on 24 to
    30 threads the pools are equal, so that each has at least 8 threads.

* **Threads of their own for the detectors of each replay worker, and fewer frames at a time before a late start.**
  * *Tried:* (a) Gave each of the 3 replay workers 4 more threads that only run its detectors, and let every pool
    measure the two photometric models side by side. (b) The same, with at least 8 threads in each pool. (c) Read 8
    instead of 32 frames at a time before a late start. (d) Kept 12 + 6 + 6 and only let every pool measure the two
    models side by side.
  * *Measured outcome:* Replay of the 580-second passage, all six rule sets, 24 threads, one or two checks for each
    division. With pools of 8 + 8 + 8 it takes 28.0 s without these changes: (b) took 28.3 and 28.7 s, (c) 28.0
    and 28.3 s. With 12 + 6 + 6 it takes 33.7 s: (a) took 28.6 s, (b) with its 12 + 8 + 8 took 28.5 s twice, (c)
    33.5 s twice. (d) was measured on the whole film, one run each: 82.9 s, against 84.2 s with 12 + 6 + 6 as before
    and 82.0 s with 8 + 8 + 8. The limit fixed beforehand was 2 s less than before, and (d) missed it.
  * *Root cause:* (a) and (b) only make up for what pools of 6 lose, and equal pools do that without more threads.
    (d) also only addresses what pools of 6 lose, and on the film it saved less than equal pools in one run of each.
    Why (c) changes nothing was not looked into.
  * *Revisit criteria:* Another division of the threads, or a video that spends much of its replay before late starts.

* **Oversubscribing 24 cores with dedicated OS threads (`PatternPool` / `apply-pat`), excess
  `AsyncPatternBounds` concurrency (`target_pattern_workers = 23`, `burst_threshold = 16/48`,
  `max_in_flight = 256/320`), and nested `bands.join` (`split_idle`) inside pattern workers.**
  * *Tried:* Spawned 10–14 dedicated OS threads for `AsyncPatternBounds` or a dedicated `apply-pat`
    thread alongside the 24-thread Rayon pool; raised pattern workers to 23, `max_in_flight` to
    256–320, or `burst_threshold` to 16/48; and nested `bands.join` (`split_idle`) inside pattern
    workers.
  * *Measured outcome:* Dedicated OS threads regressed 10-clip Ofcom wall (`18.1 -> 18.93 s`) and on
    all-six exploded `prep` (`201 -> 5,799 ms`) and `coh` (`0.68 -> 7.59 s`) on dense excerpts;
    `split_idle` + `max_in_flight = 256` bloated RSS `+2.15 GiB` and slowed `join` `25.6 -> 28.8 s`;
    `burst_threshold = 16` + `max_in_flight = 320` added `+248 core-s` pattern CPU and `+145 core-s`
    Phase 1 CPU on the full film; capping concurrency to `steady = 8 / max_burst = 8 / burst = 24`
    cut `cov` by `-333 core-s` on the full film.
  * *Root cause:* Exceeding physical core count (`> 24` runnable OS threads) triggers CFS preemption
    and L2/L3 thrashing inside Rayon barriers; unbounded concurrent pattern jobs saturate shared
    36 MiB L3 and DRAM bandwidth.
  * *Revisit criteria:* Keep total active OS threads `<= N_cores` and bound concurrent pattern jobs
    to fit within shared L3 capacity.

* **Removing `.with_max_len(1)` / coarse `Bands::run` chunking on heterogeneous P/E cores,
  32-shard `ScratchPool`, tiny `< 2 ms` `bands.run` barriers in `prepare_all6_p1b`, and lock-free
  `#[repr(align(64))]` `All6BandOut`.**
  * *Tried:* Removed `.with_max_len(1)` from `Bands::run` + 32-shard `ScratchPool` + `Mutex` queue
    `run_scratch_fine`; ran 3 `self.bands.run` barriers inside `prepare_all6_p1b` (and parallelized
    `bpos_jobs`); and replaced `Mutex<All6BandFrameOut>` with `#[repr(align(64))]` lock-free slices.
  * *Measured outcome:* Removing `.with_max_len(1)` + 32-shard `ScratchPool` regressed cycles by
    `+3.02%` (`+32.4B` instructions, `+231 MiB` RSS, `+1.22 s` sys); `prepare_all6_p1b` Rayon
    barriers regressed `prep` by `+65%` to `+124%` (`3.54 -> 5.81 s` on 6-min, `219 -> 490 ms` on
    mini-suite); lock-free `All6BandOut` was strictly neutral (`+0.04%` wall, `-0.01%` CPU).
  * *Root cause:* On heterogeneous 8P+16E CPUs, coarse static chunks stall on E-cores while P-cores
    spin in Rayon; sharding scratch by thread prevents reuse; submitting `< 1 ms` tasks to a shared
    Rayon pool busy with background pattern/replay work incurs `~5 ms` queue-wait latency; and
    uncontended `Mutex` locks totaled only `~0.23 s` over the entire 2-hour film.
  * *Revisit criteria:* Keep fine-grained `.with_max_len(1)` P/E balancing, never submit `< 2 ms`
    critical-path work to a shared busy Rayon pool, and only revisit lock-free `All6BandOut` if
    profiling shows `> 1%` wall time in `reduce_band_results_direct`.

* **Phase 1b (`p1b`) admission/WCAG/Trace scheduling experiments (speculative rollback,
  `local_bands`, serializing `wcag`/`trace`, fine-grained red parallelism, nested `bands.join`,
  `wf` tile-outer loop, `SynchronyGate` worker cap, and `PREFIX8`/`CropCntCache`).**
  * *Tried:* (a) Speculative Phase 1b WCAG with `16×16` coarse-tile rollback; (b) single-threaded
    `local_bands` for WCAG `resolved_f`; (c) serializing `wcag`/`trace` inside `p1b`; (d) lowering
    `RED_P1B_PAR_THRESHOLD` (`65,536 -> 4,096` or `16,384`), switching `p1b` to `run_scratch_fine` /
    `run_fine`, and nesting `bands.join(run_coh_and_reds, run_wt)` inside `p1b`; (e) 2-row-tile-outer
    `wf` loop; (f) capping `SynchronyGate` to `6..=8` workers + per-frame `FrameTileCounts` (`+1,236`
    LOC); (g) standalone `2 KiB` `PREFIX8` LUT + `CropCntCache` (`+950` LOC).
  * *Measured outcome:* (a) Rolled back on `50–80%` of batches (`+34 s` CPU, `47.29 s` wall); (b)
    saved `-9.3 s` CPU but regressed 10-clip wall `38.31 -> 39.99 s`; (c) stalled `p1b` past `p1`
    (`8.48 s` vs `6.71 s`); (d) regressed `wr` by `+34.0 s` on the full film (`99.8 -> 133.9 s`),
    `p1b` by `+7.2%` to `+11.1%`, and `tg` by `+59.0%` (`31.2 -> 49.7 s`); (e) regressed `wf`
    `+4.2%` normalized; (f) regressed `p1b` `+1.79%` (`-0.24%` wall, within drift); (g) neutral
    (`-0.12%` wall, `-0.06%` CPU).
  * *Root cause:* `p1b(N)` already overlaps concurrently with `p1(N+1)` inside `bands.join` and nests
    `wf || tg`; either serializing `p1b` stages or flooding the shared Rayon pool with extra nested
    `bands.join` / fine-grained tasks degrades critical-path wall time.
  * *Revisit criteria:* Keep `wf || tg` parallel inside `p1b`, keep `RED_P1B_PAR_THRESHOLD = 65_536`
    with coarse `run`/`run_scratch`, and do not add extra nested `bands.join` layers inside `p1b`.

* **Keeping a pattern search out of an unfinished share of a batch.**
  * *Tried:* A thread that waits for the rest of a batch can pick up a pattern search of about 43 ms, and
    the batch then waits for that thread. In the trial each thread counted the shares it was in. It put
    a search aside that it came across inside a share, and the first thread outside any share took it
    ([#1088](https://github.com/martinfrancois/seizurecheck/issues/1088)).
  * *Measured outcome:* 35.31 s against 35.64 s (-0.9%) for the first pass of three one-minute passages
    of a feature film in HD, all six rule sets, both reports, 24 threads, in a glibc build (the released
    Linux program uses musl). The three rounds of each program overlap: 35.27, 35.96 and 35.71 s before,
    35.74, 35.13 and 35.06 s after. Processor time rose from 690 to 694 s. The idle time of all threads
    fell from 165.2 to 153.5 s. Of that, the time a batch waited for a share held up by a search fell from
    18.1 to 10.8 s, and the time in which the thread that puts the batches together sat in a search rose
    from 13.7 to 16.1 s. Together that is 15% of what the two could have brought at most. The trial was to
    go on only from a third.
  * *Root cause:* The estimate rested on the calls found on the stack below a search. Such entries can be
    left over from earlier calls, and the changed program shows them as often as before. A power limit
    may also have taken a part of the gain: when one more thread gets busy, the clock of the others can
    fall, so that thread brings less than its own work, but still something. The clock was not recorded in
    this trial. See the paragraph on the clock in
    [Reproducing the full Dominion measurements](#reproducing-the-full-dominion-measurements).
  * *Revisit criteria:* A count inside the program, not from the stack, that shows how long a batch waits
    for a search. Compare the elapsed time and the instructions. Core-seconds also rise when the clock
    falls.

* **Helpers of the motion step as functions of their own, and wide instructions for it.**
  * *Tried:* On 2027-01-01 three helpers of `pattern/motion.rs` were no longer inlined. In another build `count_band`,
    `read_completed` and the stillness of a tile were compiled for AVX2.
  * *Measured outcome:* 1.5 s more in the motion step on a 180-second passage of the 1080p *Dominion*. The AVX2 build
    made `carried_from` 15% and the stillness 21% slower. Compiled for SSE4.2 instead, the motion step got 22% and the
    stillness 19% faster in `film_speed`.
  * *Root cause:* The helpers run for each pixel. Tiles of 16 pixels don't fill a register of AVX2, and each call out
    of such code costs a `vzeroupper`. The gain comes from `popcnt`.
  * *Revisit criteria:* AVX2 when one step covers 32 pixels without a call.

* **Four workers in the replay from 16 threads on, and a cheaper order for weak tiles.**
  * *Tried:* On 2027-01-01 a build with 4 instead of 2 workers, and one that read the columns of weakly striped tiles
    only where the rows left something open.
  * *Measured outcome:* 249 MiB more and no less time with 4 workers, 4.0% more time with the new order, both on a
    180-second passage of the 1080p *Dominion*.
  * *Root cause:* Four decoders and four sets of buffers share 16 processors. The new order lets one thread wait where
    two worked.
  * *Revisit criteria:* When a worker needs less than 150 MiB.

* **Band jobs of a batch taken from one queue, the longest of the batch before first.**
  * *Tried:* On 2027-01-02 the 68 band jobs of a batch were taken from one queue instead of the parallel iterator: in
    picture order, by the time each band took in the batch before, and by that time smoothed. The aim was the end of
    the band phase, where threads have no band job left. Three one-minute passages of a 1080p feature film (a dense
    one with short batches, a quiet one with full batches, one with many stripes), all six rule sets, 16 threads on 16
    processors, two rounds.
  * *Measured outcome:* Reports identical. First pass against the parallel iterator, mean of the rounds, in the order
    of the passages: picture order -1.9%, +1.3%, +10.2%; longest first +3.4%, +1.4%, +0.1%; smoothed -0.4%, +1.9%,
    +0.5%. A model that replays the traced job times on 24 threads gives -5 to -11% when the real time of every job is
    known in advance.
  * *Root cause:* A band's time does not predict its next one: the correlation of the time per frame with the batch
    before is 0.24, 0.33 and 0.43 (0.20, 0.32 and 0.44 divided by the speed of the core). The same job in two runs
    agrees only to 0.72, 0.57 and 0.51, and the longest job of a batch takes 2.4 to 3.1 times its band's usual time,
    so no count from the batch before can do better. Why picture order costs 10% on the passage with many stripes is
    not proven.
  * *Revisit criteria:* A forecast of a band job's time that reaches a rank correlation of 0.8 inside a batch on
    traces.

* **Band chains across batches: every band runs on into the next batch (modelled, not built).**
  * *Tried:* On 2027-01-02 every band job, pattern job and step of the first pass was timed on the three passages
    above (16 threads, two rounds), and a model replayed those times on 24 threads (8 fast cores, 16 slow ones) with
    the pattern jobs at a third of their cost. In the ideal form a band starts its job of the next batch as soon as
    its own job is done, while folding, the second phase and the commit of consecutive batches overlap on other
    threads.
  * *Measured outcome:* The model is within -5.0 to +1.7% of the six measured passes. Ideal chains against today's
    order, two rounds: -2.6% and +3.0% on the dense passage, -13.9% and -14.1% on the quiet one, -4.9% and -6.1% on
    the one with many stripes. Peak memory +6 to 9% against batches of 20 frames and +23 to 28% against batches of 12.
  * *Root cause:* The barrier between batches is not only waiting. The snapshots a band takes for a batch are decided
    from every band's folded figures and from the tiers after the commit of the batch before (in 21 to 41% of the
    batches of two passages, 90% of the third) and must be taken before the band changes. Where batches are short (80
    of 140 with at most 8 frames on the dense passage) the steps per batch take longer than the band phase, so a band
    gains nothing.
  * *Revisit criteria:* Band phases above 85% of the first pass at 24 threads with full batches on most of a film,
    snapshots that can be taken one batch late without copies, and room in the memory goal for one more batch in
    flight.

* **Commit of the batch before and folding beside the band phase (bounded by the model, not built).**
  * *Tried:* On 2027-01-02, in the model of the entry above (traced times of three one-minute passages of a 1080p
    feature film, replayed on 24 threads with pattern jobs at a third of their cost): the commit of the batch before
    runs beside the band phase instead of after it, and folding, applying and the set-up of the band phase take half
    their time.
  * *Measured outcome:* First pass, two rounds, three passages. Commit beside: -0.8 to -3.4%. Folding and applying in
    half the time: -1.4 to -4.5%. Both with the set-up in half the time: -3.0 to -7.8% with batches of up to 20 frames
    and -3.3 to -7.2% with batches of up to 12; at 16 threads with today's pattern jobs -0.9 to -4.5%.
  * *Root cause:* These steps are 6 to 10% of the capacity of 24 threads, and the model is an upper bound: it takes
    the work of a job as fixed, while measured jobs get slower when more of them run at once. Halving the folding is
    an assumption, not a design. At 16 threads the gain is inside the spread between two runs (1 to 3%).
  * *Revisit criteria:* A run of a whole film at 24 threads in which folding, applying and commit together take more
    than 8% of the wall time of the first pass.

* **More steady pattern workers at 16 threads (7 or 9 instead of 5).**
  * *Tried:* On 2027-01-02 the number of steady pattern workers was raised by a temporary switch (the burst workers
    follow from it). Three one-minute passages of a 1080p feature film, all six rule sets, 16 threads on 16
    processors, whole check, one run each, then a second job with two runs of 7 workers and three unchanged runs on
    the dense passage.
  * *Measured outcome:* Dense passage, first pass: 7.95 s with 7 workers and 8.34 s with 9 against 8.25 and 8.43 s;
    second job 8.11 and 8.20 s with 7 against 8.27, 8.34 and 8.49 s, about 2% faster, cycles the same. With 9 workers
    +1.4% instructions and 8% more time inside pattern jobs. With 9 workers the quiet passage took 6.88 s against 6.97
    s and the one with many stripes 17.2 s against 16.2 s.
  * *Root cause:* The workers take their threads from the band jobs: the wait for pattern results falls from 0.52 s to
    0.10 s and the band phases grow by as much (6.82 s to 7.41 s). 14.1 of 16 processors were busy before.
  * *Revisit criteria:* Only for runs with 16 threads, where the rule gives 5 workers: 6 or 7 may be better there. At
    24 threads the rule gives 8, which earlier entries settled.

* **Fewer analysis threads than processors, to leave the decoder a processor.**
  * *Tried:* On 2027-01-02, 15 and 14 analysis threads on 16 reserved processors instead of 16, with batches of at
    most 12 frames. The question was if the longest band jobs come from the decoder's threads taking processors. Two
    one-minute passages of a 1080p feature film (a dense one, a quiet one), all six rule sets, whole check, two
    rounds.
  * *Measured outcome:* Reports identical. First pass of the dense passage: 9.16 and 8.75 s with 16 threads, 10.30 and
    10.57 s with 15, 11.18 and 11.37 s with 14. Quiet passage: 6.82 s with 16 (its other round was disturbed: 8.62 s
    at the same processor time), 7.36 and 7.28 s with 15, 7.39 and 7.26 s with 14.
  * *Root cause:* On the quiet passage the band phases take 6.16 and 6.18 s with 15 threads against 5.80 s: they use
    every thread. On the dense passage the pattern jobs get fewer threads, and the analysis waits for room under the
    limit of pattern frames in flight for 2.23 and 2.35 s (15 threads) and 3.67 and 3.97 s (14) against 0.28 s.
  * *Revisit criteria:* None while the decoder's threads take less than one processor during the first pass.

* **Replaying only the detectors whose bounds are open (counted, not built).**
  * *Tried:* A frame is replayed with all detectors of both photometric models as soon as one of them is open. On
    2027-01-02 a trace counted for the needed frames of three cuts of a 1080p feature film, all six rule sets, which
    detectors were open.
  * *Measured outcome:* A three-minute cut: of 156 frames 70 had no bound at all, 58 had all three detectors open and
    28 had one. Two one-minute passages: 10 with all and 3 with one; 55 without a bound, 4 with all and 13 with one.
    So 18% to 23% of the needed frames could leave a detector out.
  * *Root cause:* A frame without a bound needs every detector. The frames before the needed ones build the history,
    and in the three-minute cut every stretch had frames that need all detectors, so each history has to be complete.
  * *Revisit criteria:* A video where one detector alone is open from the beginning to the end of a long stretch.

* **Counting the shown stripes with a lookup of each stripe's level, in AVX2.**
  * *Tried:* On 2027-01-02 two forms of a kernel for the count of a row of tiles in the motion stage. (a) Eight pixels
    of both maps at once, with the level of a stripe from the row above. (b) The level kept for the last stripe of
    each line, with larger shifts left to the plain code.
  * *Measured outcome:* The kernel alone against the plain code. (a) 1.1 to 1.5 times as fast on made-up maps. (b) 1.5
    times and more on made-up maps, but 10% slower on maps taken from a 1080p feature film.
  * *Root cause:* Patterns of a film are sparse (0.1% to 8% of the tiles), they move and their stripes are wide. For
    76% to 88% of the shown pixels a larger shift is tried, nearly always in vain because the two ends of the stripe
    differ in luminance.
  * *What was kept in its place:* The kernel also keeps whether the two ends have one luminance, and tries a larger
    shift only then. That form is 1.07 to 1.73 times as fast on the same maps.
  * *Revisit criteria:* None for these two forms. Time a kernel of the replay on maps of real video.

* **Pattern jobs held back for the end of the band phase, taken inside the parallel iterator.**
  * *Tried:* On 2027-01-02 the pattern pool woke no worker when frames were handed over: the band phase told it when
    its last band job was taken, and only then up to 15 workers started, until the next band phase began. The aim was
    the threads that have no band job left. Three one-minute passages of a 1080p feature film (dense, quiet, many
    stripes), all six rule sets, 16 threads on 16 processors, batches of at most 12 frames, whole check, two rounds in
    opposite order.
  * *Measured outcome:* Reports identical. First pass against the unchanged form: +37% on the dense passage, +20% on
    the quiet one (one valid pair) and +19 to +45% on the one with many stripes, at 9 busy processors instead of 13 to
    14. A model of the traced job times had given -5 to -10%.
  * *Root cause:* A thread that takes a pattern job while it waits inside the parallel iterator of the band jobs keeps
    the band phase from ending: 113 to 127 of about 130 band phases ended within 0.3 ms of such a job, a median of 19
    to 63 ms after their last band job. The unchanged form has this in 5 to 11% of the band phases, at most 0.3 s a
    pass.
  * *Revisit criteria:* None in this form. Other work for threads inside the band phase needs band jobs that are tasks
    of their own (next entry).

* **The same with every band job as a task of its own.**
  * *Tried:* On 2027-01-02 the band jobs of a batch ran as tasks of a scope, so that a thread is free after each,
    alone and with the held-back pattern jobs of the entry above, and with no pattern job on the threads of Phase 1
    and Phase 1b. Same passages, threads and rounds.
  * *Measured outcome:* Reports identical. Tasks alone: +4.2% and -7.6%, -0.3% and -5.6%, +0.1% and -0.9% (the second
    round was disturbed). With held-back pattern jobs: +19.8% and +1.0%, +6.0% and +5.3%, +7.1% and +5.1%, peak memory
    +100 to 280 MiB.
  * *Root cause:* The band phases get 19 to 23% shorter, but the pattern work does not fit behind them: a pattern job
    takes 15 to 50 ms and the next band phase begins 9 to 25 ms after the release, so 5 to 6 of the 8 to 11 jobs of a
    batch start there and the rest runs while the analysis waits for room (+0.5 to +1.2 s). Phase 1 then waits for
    Phase 1b of the batch before (+0.4 to +2.4 s), and pattern jobs take 10 to 21% more thread time when 15 run at
    once. The experiment also dropped released tasks that an excluded thread took; their share of the loss is not
    proven.
  * *Revisit criteria:* Pattern jobs at a third of today's cost, a trace on 24 processors with more than 10% of the
    threads without a band job inside the band phases, and a Phase 1b that is no longer one thread's work per batch.

* **Starting each replay shortly before the frames it is for, and following what older frames leave open.**
  * *Tried:* On 2027-01-02 a replay started 64 frames before its first needed frame, or 192, 400 and 900 if that gave
    up. It marked what only older frames could tell, kept a second count with everything that is possible, and gave up
    when a rule could find something else. Together with it the replay ran on two workers in place of three.
  * *Measured outcome:* The reports were the same. A three-minute cut with two long stretches took 14% fewer cycles,
    and ten one-minute passages 10% less time. The whole 1080p *Dominion*, all six rule sets, 24 threads, took 908 s
    in place of 900 s, although its first pass took about 25 s less. In a clip of the film's 12 stretches the replay
    took 120.5 s with 1,347 core-s in place of 85.5 s with 1,293 core-s. Its highest memory fell from 3,883 to 3,306
    MiB, because of the two workers.
  * *Root cause:* A trace of the whole film: 7 of 15 first starts gave up, nearly all because a pattern over a limit
    was on screen already at the start, so the time since when was unknown. The first start of a stretch also has to
    know in which frames a pattern was on screen since the stretch began, and decoded all of them for that, together
    about 21,800 frames against the 5,893 frames that the whole replay reads without late starts. One decoder can't
    feed 12 threads, so only 11.2 threads were busy, not 15.1.
  * *Revisit criteria:* When the first pass keeps for each frame whether a pattern was on screen for sure, and since
    when a pattern over a limit has been there. Then about 1,600 frames would do for 649 needed ones. Measure it on
    the film's own stretches, not on passages of a minute.

### Batching, memory and cache architecture

* **Raising `ALL6_MAX_BATCH_FRAMES` past the L2 / temporal-staleness sweet spot (`k = 12` pre-bit-sliced;
  `k = 20`, `24` with `u32` `lum_outs`; `k = 32` with `i16` `lum_q`).**
  * *Tried:* Increased multi-frame batch size to amortize per-batch overhead and widen parallel
    reduction (`k = 6 -> 12` with scalar counters; `k = 14 -> 20` and `24` with bit-sliced counters
    and `u32` `lum_outs`; `k = 20 -> 32` after shrinking luminance planes).
  * *Measured outcome:* `k = 12` (scalar) regressed 10-clip all-six wall `39.31 -> 40.75 s`; `k = 20`
    regressed cycles on all 3 tested clips (`+2.1B` to `+4.2B` cycles, `+300 MiB` RSS); `k = 24`
    regressed 10-clip wall `29.42 -> 31.01 s` (`+5.4%`); `k = 32` improved `photo`/`red`/`det`/`cnt`
    by `-8.0 core-s` combined, **but regressed `pat_cpu` by `+14.93 core-s` (`+3.77%`) and
    `apply_pat` by `+39.4%`** (`+11.9 core-s` net CPU regression).
  * *Root cause:* With `u32` `lum_outs` (`245 KiB`/frame/band), `k > 14` pushed per-band buffers
    (`4.92–5.90 MiB`) past the 4 MiB E-core shared L2 cache. Even after `lum_q` lifted the L2 cap,
    `k = 32` made `TemporalPatternTracker`'s `last_clean_*` checkpoint 12 frames staler, costing
    `~2×` more in pattern re-evaluations than flash/photometry saved.
  * *Revisit criteria:* Only revisit `k > 20` if `TemporalPatternTracker` updates incrementally
    within a batch (or flash and pattern batch sizes are decoupled).

* **Multi-frame 2-pass tile buffering (`batch_r/g/b` + `batch_lum`, 22-slot `code_{r,g,b}_ring`,
  and Stage-decoupled `TileBatchTrBuf`).**
  * *Tried:* Buffered 20 frames of tile SoA RGB (`230 KiB`) + dual `u32` luminance (`614 KiB`) to
    run 20-frame batch-coalesced `RedShare8` and `Extrema` deadband pruning; buffered 22 slots of
    RGB (`253 KiB`/thread) to batch-hoist solo `BT.1886` `RedShare8`; and buffered 20 frames of
    `(rise, fall)` transition bitsets (`60–100 KiB`) between `Det` and `Cnt` for block-outer ×
    `K`-frame-inner counting.
  * *Measured outcome:* 2-pass 20-frame tile buffering regressed 9-minute wall `120.5 -> 124.5 s`
    (`+79.1 core-s` CPU; `det`, `red`, `rgb`, `photo`, and `pat` all slowed); 22-slot RGB regressed
    `red(share)` `+3.5%` to `+8.2%` and `p1` wall `+813 ms`; `TileBatchTrBuf` regressed both `cnt`
    (`+4.4%` to `+6.7%`) and `det` (`+5.9%` to `+6.4%`).
  * *Root cause:* Buffering 20 frames per tile pushed working sets out of 32 KiB L1D (`253 KiB` or
    `60–100 KiB`) and past the 4 MiB shared L2 across 4-core E-core clusters (`4 × 1.6 MiB =
    6.4 MiB > 4 MiB`), while H.264 motion invalidated enough pixels per 64-px block that Pass B still
    ran on most blocks anyway.
  * *Revisit criteria:* Keep the Phase-1 tile loop single-pass within the 3-slot L1D working set
    (`<= 34 KiB`/thread) on CPUs with `<= 4 MiB` shared cluster L2 caches.

* **Raising `ReplayWindow` to `1,024` frames and `History::spares` to `160` + `thread_local!`
  `ScratchPool`.**
  * *Tried:* Increased `ReplayWindow` max frames from `512` to `1,024`, raised `History::spares`
    from `48` to `160`, and moved `ScratchPool` to `thread_local!`.
  * *Measured outcome:* `ReplayWindow = 1,024` bloated RSS from `~4.9 GiB` to `8.8–9.1 GiB` (`+4 GiB`)
    and delayed gap-reset rolling by 512 frames; `History::spares = 160` + `TLS_SCRATCH` added
    `+1.75 GiB` RSS (`6.17 -> 7.92 GiB`), triggering `kswapd0`/`kcompactd0` kernel reclaim stalls.
  * *Root cause:* Retaining hundreds of extra full-resolution frames and per-thread cold scratch
    buffers provides no replay speedup once keyframe seeking works, while exhausting RAM headroom.
  * *Revisit criteria:* Keep `ReplayWindow <= 512` frames and `History::spares <= 48` (unless frame
    planes shrink substantially and `roll_phase` decouples from `near_eviction`).

* **Band-uniform `epoch` in bit-sliced `flash::map::BandRuns` (`72 B/block`).**
  * *Tried:* Stored a single `epoch: FrameNumber` per 16-row band (`BandStorage::BitSliced { epoch,
    blocks }`, 72 bytes per 64-pixel block) instead of per-block epochs to save 8 bytes per 64
    pixels (`0.26 MiB` per 1080p map).
  * *Measured outcome:* Passed single-frame `take_each` and `take_packed` unit tests, but broke
    bit-exact parity on the 120-second *Dominion* excerpt across ISO 9241-391, ITU-R BT.1702,
    Ofcom Annex 1 and NHK/JBA (`576` luminance flash-map cells and up to `128` red cells counted
    extra run starts; HTML length differed by 19 bytes).
  * *Root cause:* `batch_all6` processes 2-row tiles in tile-outer, frame-inner order (`f = 0..k`
    for each tile). When tile 0 reached a frame that rebased the band's shared `epoch` forward, it
    subtracted the epoch delta from untouched tiles 1..7 that were still at `f = 0`, expiring valid
    in-window transitions for those tiles before their batch frames ran.
  * *Revisit criteria:* None. `BandRuns` is gone: the map keeps no runs of its own any more and reads
    from the count which runs start
    ([ADR 0608](adr/0608-the-map-of-the-flashes-adds-up-the-runs-the-count-starts.md)). Don't bring
    a copy back, whatever its size.

* **Trimming `PreScanScratch::raster` without clearing coupled `touched` (and unconditionally
  dropping `dot_rows`).**
  * *Tried:* Reset `dot_rows`, `exact_u32`, `chains`, `samples`, `map` and `raster` to empty
    vectors in `PreScanScratch::trim_cold()` when `AsyncPatternBounds` workers returned idle.
  * *Measured outcome:* Panicked at `crates/seizurecheck-core/src/pattern/scan.rs:16000`
    (`index out of bounds: the len is 0 but the index is 602010`, signal 6 at sec 11 on the
    120-second *Dominion* excerpt) and failed `a_replacement_worker_reuses_the_returned_scratch`.
  * *Root cause:* `EdgeCache::sparse_presence` drains `touched` indices to zero old pixels in
    `raster` before calling `raster.resize(width * height, [0; 4])`; clearing `raster` while
    leaving stale indices in `touched` indexed past the empty vector. Small `dot_rows` allocations
    also carry negligible memory and are expected to persist across warm worker reuse.
  * *Revisit criteria:* Always clear `touched` together with `raster`, and only drop `dot_rows`
    when its capacity exceeds 64 KiB (guarded by
    `prescan_scratch_trim_cold_clears_coupled_raster_and_touched`).

* **Spilling temporary PNG stills to `/tmp` (`std::env::temp_dir()`) on Linux.**
  * *Tried:* Considered using default `tempfile::tempfile()` (`/tmp`) for the raw PNG still spill
    file during HTML report preparation.
  * *Measured outcome:* Rejected before adoption after verifying mount backing: on Linux systems
    where `/tmp` is mounted on `tmpfs`, writing ~4.1 GB of raw PNG stills to `/tmp` moves memory
    out of process `RssAnon` into kernel `Shmem`/`tmpfs` without freeing system RAM.
  * *Root cause:* `tmpfs` pages remain backed by RAM/swap rather than real disk.
  * *Revisit criteria:* Always prefer the HTML output directory (`picture_cache_dir`, guaranteed on
    the same disk filesystem as the final HTML report), falling back to `/var/tmp` on Unix and
    `std::env::temp_dir()` only when neither is writable.

* **Relying solely on phase-boundary `malloc_trim(0)` without `mallopt(M_MMAP_THRESHOLD, 1 MiB)`.**
  * *Tried:* Tested Wave 1 + Wave 2 on full 1080p *Dominion* with phase-boundary `malloc_trim(0)`
    between Pass 1, `replay_parallel` and report writing, leaving glibc's dynamic
    `M_MMAP_THRESHOLD` enabled.
  * *Measured outcome:* Cut total anonymous memory by 55.9% (`26.67 -> 11.76` GiB) and eliminated
    swap, but left peak RSS at `11.76` GiB (42.4% reduction, short of the 50% / `10.21` GiB target).
    RSS climbed monotonically from `2.19` GiB to `11.76` GiB over 80 seconds across the 77 threads
    of `replay_parallel`, then dropped `9.83` GiB instantaneously upon exit and `malloc_trim(0)`.
  * *Root cause:* glibc dynamically raises `M_MMAP_THRESHOLD` up to 32 MiB after the first freed
    large allocation, pinning freed 4 to 16 MiB frame, luminance and map buffers inside per-thread
    arenas until an explicit trim. Setting `M_MMAP_THRESHOLD = 1 MiB` and `M_TRIM_THRESHOLD = 128 KiB`
    once at startup cut full *Dominion* peak RSS a further `3.49` GiB (`11.76 -> 8.27` GiB, `-59.5%`
    total) while also improving wall time (`21m21s -> 21m01s`).
  * *Since then:* `M_MMAP_THRESHOLD` is `128 KiB`, because glibc could refuse a block with a higher one, and
    `M_TRIM_THRESHOLD` is no longer set
    ([ADR 0701](adr/0701-blocks-from-128-kib-get-a-mapping-of-their-own.md)).
  * *Revisit criteria:* Re-evaluate only if switching away from glibc on Linux or if a future
    unpooled hot loop allocates `>= 1 MiB` buffers per frame.

* **Resting pattern workers that keep their large buffers for 128 frames.**
  * *Tried:* `trim_cold` frees the buffers of a worker each time the queue is empty. Each worker kept them
    until 128 frames were handed in, or until the last frame.
  * *Measured outcome:* Alone `-3.1%` processor time and `597k -> 347k` page faults (fast cuts clip, 1080p,
    30 fps, Ofcom, 4 threads). Together with groups at 30 fps nothing: `72.3%` against `71.8%` of the time
    before, with `325k` and `326k` page faults. No difference with all six rule sets, on two other clips
    or on two excerpts of *Dominion*.
  * *Root cause:* The queue ran empty that often only while frames were analysed one by one.
  * *Revisit criteria:* When `trim_cold` shows up in kernel time on a video that is analysed in groups.

* **Capping glibc `MALLOC_ARENA_MAX` (8, 4, or 2) on top of `M_MMAP_THRESHOLD` tuning.**
  * *Tried:* Set `MALLOC_ARENA_MAX` to 8, 4, and 2 on the 120-second 1080p *Dominion* excerpt
    (all six rule sets, 24 threads, glibc build) after `mallopt(M_MMAP_THRESHOLD, 1 MiB)` was
    already active.
  * *Measured outcome:* Cut peak RSS by only 56 to 132 MiB while slowing wall time by up to 11%
    at `MALLOC_ARENA_MAX=2`.
  * *Root cause:* Once `M_MMAP_THRESHOLD` bypasses per-thread arenas for multi-megabyte buffers,
    only small high-frequency allocations remain in arenas; squeezing 24+ threads onto 2 to 4 arenas
    serializes arena locks for negligible RSS savings.
  * *Revisit criteria:* None while `M_MMAP_THRESHOLD <= 1 MiB` handles multi-megabyte buffers.

* **Shrinking `BS_RING_W` in `flash::counting` from 64 to 32 slots.**
  * *Tried:* Evaluated halving the bit-sliced ring width `BS_RING_W` from 64 to 32 in
    `crates/seizurecheck-core/src/flash/counting.rs` to save half the bit-sliced ring memory.
  * *Measured outcome:* Rejected on design inspection before building.
  * *Root cause:* At 25 fps, a 1-second counting window holds 25 frames and `batch_all6` commits up
    to 20 frames per batch (`25 + 20 = 45 > 32` slots needed across a single batch without wrap
    overwrite). Halving `BS_RING_W` would force smaller batches or break lossless bit-sliced batch
    indexing.
  * *Revisit criteria:* Only if `ALL6_MAX_BATCH_FRAMES` drops to `<= 6` frames.

* **Hard-capping `replay_parallel`'s `shared_worker_pool` to 8 entries under all six rule sets.**
  * *Tried:* Bounded `shared_worker_pool` in `crates/seizurecheck-core/src/analysis/replay.rs` to
    8 `ReplayBatchWorkerScratch` entries regardless of concurrency.
  * *Measured outcome:* Starved 16 concurrent Phase-1 replay jobs under all six rule sets, adding
    `+320k` voluntary context switches and `+590k` minor page faults as workers dropped and
    reallocated scratch sets.
  * *Root cause:* Under all six rule sets, the replay batch pool must keep a scratch set for each
    frame measured at the same time: 12 with 2 replay workers and batches of 6 frames, as here. The
    3 workers of today usually measure 6 frames at the same time in batches of 2. With two photometric
    models a frame can split into two jobs, so up to 12. For a moment a worker can measure two batches
    ([ADR 0713](adr/0713-a-replay-worker-reads-on-while-it-measures.md)), so twice as many. Sets above
    the cap are freed after use. A smaller cap churns multi-megabyte scratch allocations on every batch.
  * *Revisit criteria:* Size `shared_worker_pool` to active replay batch concurrency
    (`max_worker_pool = 12` for 3 workers with batches of 2 frames under two photometric models).

* **Lowering `History::MAX_SPARES` to 8 or 12.**
  * *Tried:* Reduced `History::MAX_SPARES` in `crates/seizurecheck-core/src/flash/history.rs` from
    16 to 8 and then to 12.
  * *Measured outcome:* Under Ofcom alone on the 120-second *Dominion* excerpt (musl), lowering
    to 8 added `+383k` minor page faults as `History::take_buffer` missed the spare pool and
    zero-faulted fresh 8.3 MiB luminance planes.
  * *Root cause:* `History::spares` must cover `batch.rs` (`MAX_BATCH_FRAMES = 7`) and pipelined
    replay batch lookbacks without evicting planes that the next batch immediately needs.
  * *Revisit criteria:* Revisit only if `History` spare caps are split per plane element width or
    per pass (e.g. a smaller cap for 2-frame `batch_all6` tail histories vs `batch.rs`).

* **Misaligning `PhotometryStage::MAX_LUM_Q_SPARES` or `AsyncPatternBounds::max_in_flight`
  against `ALL6_MAX_BATCH_FRAMES = 20`.**
  * *Tried:* (a) Capped `MAX_LUM_Q_SPARES` at 24 while `AsyncPatternBounds::max_in_flight` was
    still 48; (b) lowered `max_in_flight` to 18 (`< ALL6_MAX_BATCH_FRAMES`) and `MAX_LUM_Q_SPARES`
    to 20.
  * *Measured outcome:* Both caused continuous 4.15 MiB `lum_q` drop/re-fault churn across
    overlapped 20-frame batches. In (b), Pass-1 minor page faults on the 580-second *Dominion*
    passage (musl) jumped by `+10.82 M` (`15.27 M -> 26.09 M`) and Pass-1 kernel time rose by
    `+80.4 s` (`85.3 s -> 165.7 s`).
  * *Root cause:* Without early `lum_q` release, lowering `max_in_flight` below
    `ALL6_MAX_BATCH_FRAMES` or capping `MAX_LUM_Q_SPARES` below 24 let overlapped `p1(N+1)` batches
    drain spares to zero while `batch N`'s frames were still in flight and then drop excess planes
    on return. Once proven-clean Pass-1 frames return their `lum_q` plane directly on pattern
    workers (`BoundPlane::OracleOnly`), `MAX_LUM_Q_SPARES = 20` is enough to cover one full
    `ALL6_MAX_BATCH_FRAMES` batch of idle spares without drop/re-fault churn.
  * *Revisit criteria:* Keep `max_in_flight` at or above two `ALL6_MAX_BATCH_FRAMES` batches
    (`(max_concurrent * 8).clamp(48, 80)` bounded by the `512` MiB luminance cap) and pair
    `MAX_LUM_Q_SPARES = 20` with early `lum_q` return (`BoundPlane::OracleOnly`) on proven-clean
    Pass-1 frames.

* **Lowering `ReplayWindow`'s hard 256-frame cap in `ParallelAnalyzer`.**
  * *Tried:* Lowered the hard 256-frame eviction cap inside `ReplayWindow::trim` in
    `crates/seizurecheck-core/src/analysis/parallel.rs` to 128, 176, and 192 frames.
  * *Measured outcome:* Failed `phase_checkpoint_outlives_the_256_picture_window`, which verifies
    small-resolution checkpoint behavior across a 256-picture window.
  * *Root cause:* Low-resolution clips fit 256 frames in a few megabytes and rely on the 256-frame
    window for in-memory replay; HD+ memory pressure comes from byte size (`3.0 MiB` per 1080p
    YUV420p8 frame), not small-frame count.
  * *Revisit criteria:* Bound HD+ retention through the CLI byte budget (`recent_budget`) rather
    than shrinking the small-frame 256-picture cap.

* **Sharing a single `MapBufferPool` (`MAX_POOLED = 8`) across parallel replay workers with
  mid-batch trimming.**
  * *Tried:* Replaced per-worker `MapBufferPool`s in `replay_parallel` with one shared
    `Arc<MapBufferPool>` (`MAX_POOLED = 8`) while leaving `self.map_pool.trim(max_spares)` active
    inside `Analyzer::trim_replay_spares` (tested first on 2 workers with musl's allocator, and
    later as `shmap8-trim` on 3 workers with 4-frame batches under mimalloc 3.7.2).
  * *Measured outcome:* On the 580-second multi-stretch *Dominion* passage (all six rule sets,
    24 threads, musl), replay peak RSS fell to `3.42` GiB, but on 2 workers total user time
    regressed by `+70 s` (`2,739.9 -> 2,809.9 s`, `+2.6%`) and minor faults rose to `43.51 M`;
    restoring per-worker `MapBufferPool` with 2 replay workers recovered the entire `+70 s`
    (`2,731.6 s` user) at `3.34` to `3.41` GiB. On 3 workers with mimalloc 3.7.2
    (`MIMALLOC_ARENA_PURGE_MULT=0`), `shmap8-trim` cut peak RSS by `-290` to `-410` MiB but still
    added `+1.68 M` (`+5.02%`) minor page faults and high replay-time variance.
  * *Root cause:* Lock contention and pool misses forced repeated `15.8` MiB (`16.6` MB) `MapPixel`
    allocations and zeroing, with mid-batch `self.map_pool.trim(max_spares)` from one worker's
    batch boundary the likely driver of sibling map evictions. Removing mid-batch trimming from
    `trim_replay_spares` and capping the shared pool at 6 entries
    ([ADR 0711](adr/0711-share-one-six-entry-map-buffer-pool-across-parallel-replay-workers.md))
    captured `-194` MiB mean (`-278` MiB max) at only `+1.23%` minor faults.
  * *Revisit criteria:* Keep the shared 6-entry `MapBufferPool` without mid-batch trimming; never
    re-enable per-batch `map_pool.trim` on a shared parallel-replay pool.

* **Returning `PatternDetector::spare_map` to `MapBufferPool` after every replay frame (`nospare`).**
  * *Tried:* Returned `PatternDetector::spare_map` (`16.6` MiB at 1080p) to `MapBufferPool` after
    each frame instead of keeping one spare per active detector.
  * *Measured outcome:* On the 580-second *Dominion* passage (all six rule sets, 24 threads,
    mimalloc 3.7.2, `MIMALLOC_ARENA_PURGE_MULT=0`), three alternating pairs at `--memory 20GB`
    showed `+1.4 +/- 65.1` MiB mean peak RSS (`-56.7` MiB max, below the 80 MiB bar); on top of
    2-frame batches and the shared 6-entry map pool (`--memory 32GB`), `VmHWM` rose from `4,124.8`
    MiB (`0` swap) to `4,186.0` MiB (`+61.2` MiB, `64.0` MiB swap).
  * *Root cause:* Active detectors immediately re-acquire a map on the next frame, so returning
    `spare_map` per frame only increases pool traffic without reducing live peak maps.
  * *Revisit criteria:* Only revisit if detectors stay idle across stretches while keeping
    `spare_map` allocated.

* **Stripping `Integral` and `Cover` buffers in `P1B_SYNC_SCRATCH_FULL_CAP = 2`.**
  * *Tried:* Kept only 2 full `Scratch` entries in `P1B_SYNC_SCRATCH_POOL` and cleared `set`,
    `other_set`, and `cover` (`24.9 MiB` total at 1080p) on the remaining 6 pooled entries in
    `crates/seizurecheck-core/src/flash/admission.rs`.
  * *Measured outcome:* Added `+11.3 M` Pass-1 minor page faults (`14.59 M -> 25.88 M` in Pass 1)
    and `+36 to +87 s` of Linux kernel time on the 580-second *Dominion* passage (musl).
    Reverting full-buffer stripping and instead capping the intact pool at 6 entries eliminated those
    `+11.3 M` extra Pass-1 faults (`25.88 M -> 14.59 M`) and cut Pass-1 system time from `149.6 s`
    to `113.2 s` (and `85.3 s` after later flash-stage cleanups).
  * *Root cause:* `SynchronyGate::decide_batch_packed` checks out up to 6 `Scratch`es concurrently
    on flashing batches; stripping `24.9 MiB` (`6,374` 4 KiB pages) from 4 to 6 of them forced
    re-faulting on every flashing batch.
  * *Revisit criteria:* Keep pooled `SynchronyGate` scratches intact and bound memory via pool
    count (`P1B_SYNC_SCRATCH_POOL_CAP = 6`) rather than stripping hot fields on drop.

* **Per-frame `Staging::trim_pass1_cold()` during Pass 1.**
  * *Tried:* Freed `Staging::chains` and `Staging::samples` after every active Pass-1 pattern
    frame.
  * *Measured outcome:* Added roughly `+2 M` minor page faults on dense pattern passages without
    lowering steady-state Pass-1 peak RSS (the fallback buffers were still allocated during dense
    frames).
  * *Root cause:* Dropping and immediately reallocating `Chains` (`~39 MiB`) across consecutive
    dense pattern frames adds kernel zero-fill overhead while leaving peak RSS unchanged during
    dense scenes.
  * *Revisit criteria:* Trim cold `Staging` buffers only at phase boundaries or idle worker return,
    never per frame.

* **Capping `Ledger::bound_scratches` on return while fanning out 24 concurrent `compact_recent_range`
  tasks.**
  * *Tried:* Capped `bound_scratches.len()` at 4 in `ScratchGuard::drop` while still submitting
    every frame in `to_scan` as a separate Rayon task across 24 threads in
    `crates/seizurecheck-core/src/pattern/detector/bounds.rs`.
  * *Measured outcome:* Up to 20 Rayon workers still allocated throwaway `PreScanScratch` sets
    concurrently and immediately dropped them, causing `+500 MiB` transient Pass-1 RSS spikes and
    thousands of extra minor faults.
  * *Root cause:* Bounding a pool on return does not bound peak concurrent allocations unless the
    fan-out itself is chunked to the pool cap. Chunking `to_scan` into `<= 2` chunks and clearing
    idle `CompactPlanes` on return removed the transient spike cleanly.
  * *Revisit criteria:* Always chunk `compact_recent_range` to `MAX_BOUND_SCRATCHES`.

* **Raising multi-worker 1080p replay `current_batch_cap` from 6 to 8.**
  * *Tried:* Raised `current_batch_cap` in `replay_parallel` (now `REPLAY_BATCH_FRAMES`, 2) from 6 to 8
    after restoring per-worker `MapBufferPool` to see if wider batches reduced replay user time.
  * *Measured outcome:* Raised replay peak RSS on the 580-second *Dominion* passage by `+930 MiB`
    (`3.36 -> 4.27 GiB`) while delivering worse user time (`2,745.9 s` at `batch_cap = 8` vs
    `2,731.6 s` at `batch_cap = 6`).
  * *Root cause:* Two extra in-flight replay frames per worker across 2 workers allocate additional
    luminance, grey-code, and map working sets and increase L3 cache pressure without improving
    12-thread per-worker scaling.
  * *Revisit criteria:* Measure workers and batch size together, as in
    [Workers and batches of the replay](#workers-and-batches-of-the-replay).

* **Lowering steady `AsyncPatternBounds` workers on `>= 16` threads from 8 to 6.**
  * *Tried:* Changed `target_pattern_workers` / `default_workers` on `>= 16` threads from
    `(threads / 3).clamp(4, 8)` (8 on 24 threads) to `(threads / 4).clamp(4, 6)` (6 on 24 threads)
    while keeping `max_burst = 1`, `flush_max_burst = 0`, `max_in_flight = 24`, and
    `MAX_LUM_Q_SPARES = 24`.
  * *Measured outcome:* In warmed alternating A/B/C on the stripe-heavy 120-second *Dominion* passage (all six rule
    sets, 24 threads, musl, base [state 3](#states-of-the-code-between-070-and-100)), 6 steady workers saved only
    `38 MiB` peak RSS over 8 steady workers (`3.39 GiB` vs `3.42 GiB`, both `-1.89 GiB` below the `5.23 GiB` base),
    while regressing mean user time by `+28.4 s` (`823.7 s` vs `795.3 s` for 8 workers and `814.4 s` for base). On
    the 580-second passage, 8 steady workers cost only `+43 MiB` peak RSS (`3.62 GiB` vs `3.57 GiB`) while cutting
    `-0.53 M` minor faults (`33.60 M` vs `34.13 M`) and `-20.5 s` kernel time (`173.5 s` vs `194.0 s`).
  * *Root cause:* Under that trial's tight burst limits (`max_burst = 1`, `flush_max_burst = 0`,
    and disabled `caller_scratch` on large pools), the 2 extra steady workers added only ~40 MiB
    while preventing pattern queue starvation on dense stripe scenes. (On 24 threads today,
    `max_burst` and `flush_max_burst` are restored to `8` and `8` alongside caller draining; see
    the next entry.)
  * *Revisit criteria:* Keep 8 steady pattern workers on `>= 16` threads (`(threads / 3).clamp(4, 8)`).

* **Tight Pass-1 `AsyncPatternBounds` queue (`20..=24` frames) and disabled burst/caller workers
  (`max_burst = 1`, `flush_max_burst = 0`, no caller drain on `>= 6` workers).**
  * *Tried:* Capped `max_in_flight` to `(max_concurrent * 4).clamp(20, 24)`, `max_burst` to `1`,
    and `flush_max_burst` to `0` (with no caller-thread draining in `take_next_blocking`) on
    `max_concurrent >= 6` alongside `MAX_LUM_Q_SPARES = 24`.
  * *Measured outcome:* On three 60-second *Dominion* passages (first pass, all six rule sets,
    24 threads on 24 processors), those tight limits lowered peak RSS to `3,669` MiB (against
    `4,846` MiB on the unmodified base) but cost **`+18.9%` first-pass elapsed time** (`14.3`
    busy processors against `18.3` on the base). Restoring only burst/caller workers reduced the
    loss to `+12.5%` (`15.6` busy, `3,758` MiB); restoring only the `48..=80`-frame queue reduced
    it to `+9.5%` to `+10.4%` (`15.9` busy, `4,043` MiB); restoring both together cut the elapsed
    difference to **`+1.9%`** (rounds `+3.5%`, `+0.2%`, `18.2` busy processors, `4,126` MiB peak
    before adding early `lum_q` return on proven-clean frames and capping idle spares to `20`).
  * *Root cause:* A 20-to-24-frame queue equals one `ALL6_MAX_BATCH_FRAMES` (`20`) batch, forcing
    `batch_all6` to drain in-flight pattern frames to zero before submitting the next batch, while
    disabling burst workers and caller draining starved pattern pre-scans during busy scenes.
  * *Revisit criteria:* Keep the `(max_concurrent * 8).clamp(48, 80)` frame cap bounded by `512`
    MiB of retained luminance and restored burst/caller workers; save Pass-1 memory instead by
    returning `lum_q` early on proven-clean frames (`BoundPlane::OracleOnly`), capping idle
    `lum_q_spares` at `ALL6_MAX_BATCH_FRAMES` (`20`), and sharing large scratch buffers without
    blocking.

* **Other ways to give the edge lists of the pattern workers back during the first pass.**
  * *Tried:* A worker drops its lists above 8 MiB every 16 frames and when it runs out of work
    ([ADR 0702](adr/0702-a-pattern-worker-drops-the-edge-lists-of-a-busy-frame.md)). Other forms: a limit
    of 2 or 4 MiB; 2 MiB, but a worker that waits keeps its lists for 16 frames; and 2 MiB, but one, two or four
    waiting workers always keep theirs.
  * *Measured outcome:* *Tears of Steel* and *Sintel* in 1080p, all six rule sets, 24 threads on four processors,
    musl's own allocator, against lists that stay. In one run, two pairs for each film, 2 MiB took 4.2% longer, 2
    MiB with waiting 1.6% and 8 MiB 0.7%. In another, four pairs for each film, 4 MiB took 5.2% longer on *Tears of
    Steel* and 1.5% on *Sintel*, 3.3% on the mean, and 8 MiB 3.0%. The peaks with 4 MiB were no lower: 2,289
    against 2,279 MiB, and 2,926 against 2,923 MiB. In a third, two pairs on *Tears of Steel* alone, one, two and
    four workers that keep their lists took 9.0%, 5.6% and 2.7% longer, and 2 MiB at once 7.1%. The two pairs for
    four workers gave 0.7% and 4.7%. On 24 processors, with 24 threads and trial builds with mimalloc 3.7.2,
    waiting took 1.5% longer than 2 MiB at once on a passage of 580 seconds, two runs each, with a peak about 150
    MiB higher. The reports were the same.
  * *Root cause:* Not proven. Workers that keep up with the video probably run out of work after almost every
    frame, so that a low limit gives memory back and fetches it again each time: 11.8 million page faults on
    *Tears of Steel* with 2 MiB, 8.2 million with lists that stay.
  * *Revisit criteria:* Waiting with a limit of 8 MiB was not measured. Try it if the 8 MiB form costs time on
    a usual number of threads.
  * *Known cost of the shipped form:* With glibc's allocator, 24 threads on four processors and `--memory` of 6 or
    17 GB, the peak of stripe clips in 1080p, 2 and 6 seconds long, rose by 3% to 7%. With mimalloc or a single
    glibc arena it didn't. Dropping the undo lists or the chains has no part in it. ADR 0702 has the table.

* **Three small loops in the closures of the batched pass over all six rule sets.**
  * *Tried:* Copied and counted strong turns only in blocks that have any, found the blocks with turns eight at
    a time, and merged the lowest and highest luminance of two blocks at once, the last two with the crate
    `wide` ([ADR 0681](adr/0681-explicit-vector-instructions-come-from-the-crate-wide.md)).
  * *Measured outcome:* No gain on a feature film against the same program without them: +0.17% ± 0.26 processor
    time on three one-minute passages in HD (six runs of each program for each passage, 16 reserved processors,
    in the small parallel pass because of `--memory 14GB`).
    Six public clips took 0.30% ± 0.12 less on the mean, from -0.84% to +0.02%, on GitHub's Linux runners as in
    the entry on short turns. The reports were the same.
  * *Root cause:* Not proven. The three loops were estimated beforehand at no more than about 0.6% of the processor
    time of the film, so there was little to gain.
  * *Revisit criteria:* Only together with a change that makes a copy or a loop unnecessary.

* **Less memory in the first pass through smaller batches and fewer waiting frames.**
  * *Tried:* On 2027-01-01 batches of 12 frames in place of 20, at most 28 frames waiting for the pattern check, and 4
    instead of 8 extra threads for it, each in trial builds with many other changes.
  * *Measured outcome:* The film's peak fell from 3.97 to 2.45 GiB with all changes together, but fewer processors
    were busy, 17.5 instead of 19.3, and the whole 1080p *Dominion* took 16m01s and, beside other work, 17m24s. Going
    back to the larger numbers cost 253 to 348 MiB and gained 1.1% of time on five passages.
  * *Root cause:* With few frames waiting, the threads of the pattern check run dry or are woken too late, and the
    flash check waits for them.
  * *Revisit criteria:* When the analysis of a batch and the next batch overlap.

* **Leaving out the second photometric model's luminance until a pattern scan needs it.**
  * *Tried:* On 2027-01-01 the first pass kept only the 16-bit luminance under BT.1886, and the pattern check computed
    the one of Ofcom's table from the decoded frame when it scanned. On 2027-01-02 both planes were left out in
    another trial build.
  * *Measured outcome:* About 112 MiB less, and by estimate 400 to 500 core-s more on the whole 1080p *Dominion*.
    Without both planes the peak fell by 329 and 372 MiB, and two one-minute passages took 3.5 and 9.7% more processor
    time.
  * *Root cause:* Nearly every frame of a film is scanned, so the conversion runs a second time for nearly every
    frame.
  * *Revisit criteria:* When converting a whole frame costs less than about 1 ms.

* **Giving buffers back to the system after every frame.**
  * *Tried:* On 2027-01-01 the planes of the detailed map shrank on every return, the edge lists were dropped after 4
    frames instead of 16, and limits for what a thread keeps were lowered.
  * *Measured outcome:* Up to 190 MiB less, but 3.6 to 4.3 million more page faults and 4 to 6 s more system time on
    passages of the 1080p *Dominion*. Shrinking only after 8 quiet frames kept the gain without the faults.
  * *Root cause:* The next frame needs the same memory again, and the system clears every page it hands out.
  * *Revisit criteria:* None. Wait for several quiet frames before giving memory back.

* **Huge pages from mimalloc, tried again on the whole check (`MIMALLOC_ALLOW_THP=1` and `=2`).**
  * *Tried:* On 2027-01-02 the release program ran two one-minute passages of a 1080p feature film under all six rule
    sets, with 24 threads on 16 reserved processors of the Core Ultra 9 285, without huge pages and with both settings
    of mimalloc 3.7.3 that allow them. The idea was that the stripe check jumps from row to row, a page of 4 KiB each
    time.
  * *Measured outcome:* One round. Passage 1: 10.5 s without, 15.4 s and 13.5 s with huge pages. Time in the system
    rose from 6.3 s to 39.9 s and 25.5 s, while the cycles of the program itself fell by 1.4% and 1.8%. Passage 7,
    setting 1: 39.7 s to 55.4 s, system 15.5 s to 78.8 s, own cycles +3.3%. The reports were the same.
  * *Root cause:* Misses of the address tables cost little here: 0.08 thousand million for 443 thousand million
    cycles. The system has to clear and find 2 MiB at a time, for buffers that come and go with every group of frames.
  * *Revisit criteria:* When the large planes stay allocated for a whole check, for those planes alone, and only if a
    profile shows a large share of page walks.

* **Less work once per batch in the first pass (measured, not built).**
  * *Tried:* On 2027-01-02 a trial build limited a batch to 10 frames in place of 20 and timed the start of the bands,
    the start and end of the tiles and every frame of a tile. The question was whether loading the states and the two
    earlier pictures, once per batch, is worth making smaller.
  * *Measured outcome:* Whole checks of two one-minute passages of a 1080p feature film, all six rule sets, `--threads
    24 --memory 32GB` on 16 reserved processors, two rounds, same reports. Dense passage: 113 batches 453.1 G cycles,
    151 batches 456.2 G. Quiet passage: 77 batches 330.9 G, 150 batches 337.1 G. That is 0.08 G cycles a batch, so
    2.0% of a check with 113 and with 77 batches. With a limit of 12 frames (125 batches) it works out to 2.3% and
    3.1%. By the timers the first frame of a tile takes 1.2 to 1.6 core-s more than a later one, of 152 and 110
    core-s.
  * *Root cause:* The states come from main memory once per batch, and up to 20 frames share that.
  * *Revisit criteria:* When batches are shorter than 8 frames in a pass that decides the run time. With 4 frames a
    batch the same work weighs up to five times as much ([ADR
    0651](adr/0651-a-parallel-pass-with-few-frames-at-once-runs-with-little-more-memory.md)).

* **Tiles of 1 row or of 4 rows instead of 2 inside the band jobs.**
  * *Tried:* On 2027-01-02 the height of a tile in the band jobs was set to 1 row and to 4 rows by a temporary switch,
    to fit the hot state of a tile into the slow cores' share of the second-level cache. Two one-minute passages of a
    1080p feature film, all six rule sets, 16 threads on 16 processors, whole check, one run each against two
    unchanged runs.
  * *Measured outcome:* Reports identical. 1 row: +13.0% and +16% instructions, +5.7% and +10% cycles, missed cache
    lines per pixel and frame unchanged (67.9 B against 68.3 and 70.3 B), first pass 8.40 s against 8.25 and 8.43 s on
    the dense passage and +5.5% on the quiet one. 4 rows on the dense passage: +2.5% instructions, +2.6% cycles, 71.3
    B.
  * *Root cause:* The hot state of a tile of 2 rows fits well enough: halving it saves no misses. A tile of 1 row
    cannot use the conversion that skips unchanged blocks of 16 by 2 pixels, which needs an even number of rows for
    4:2:0, so every tile takes the full conversion. Why 4 rows cost more is not proven (presumably tiles that are
    skipped whole get rarer).
  * *Revisit criteria:* A measurement that shows the misses inside band jobs rising with the number of threads. 1 row
    only for input that is not 4:2:0.

* **Less work on the state that is read and written once per batch.**
  * *Tried:* On 2027-01-02 the cost of the work per batch (state of the bands read and written, planes kept for the
    next batch, the sweep that attaches tiles again, set-up) was measured before any restructuring, by limiting a
    batch to 10 frames and by leaving the sweep out. A dense one-minute passage of a 1080p feature film, all six rule
    sets, 16 threads on 16 processors, whole check.
  * *Measured outcome:* Reports identical. 132 batches of 11.4 frames: 1,062.4 and 1,063.9 thousand million
    instructions, 420.5 and 424.9 thousand million cycles, 68.3 and 70.3 B of missed cache lines per pixel and frame.
    177 batches of 8.5 frames: +0.2% instructions, +1% cycles, 72.3 B. Without the sweep nothing measurable.
  * *Root cause:* The misses fit 60 B plus 100 B divided by the frames in a batch. With 12 to 20 frames a batch the
    work per batch is 5 to 8 B of 65 to 68 B and under 1% of the instructions: the state of a band is read and written
    once for that many frames of work on it.
  * *Revisit criteria:* A pass with batches under 8 frames that decides the run time of a film.

* **Cold planes written through a copy from hot scratch, to avoid the read of the target lines.**
  * *Tried:* On 2027-01-02 a stand-alone program wrote 48 planes of 4.1 MB (`i16`, together more than the third-level
    cache) 6 times in pieces of 7,680 bytes on one reserved fast core of the Core Ultra 9 285, two jobs of 3 runs.
    Each piece was computed straight into the plane, or computed into a scratch that stays in the cache and then moved
    by `copy_from_slice`, `rep movsb`, `rep movsq` or non-temporal stores.
  * *Measured outcome:* Missed bytes per byte written and cycles per byte: straight 1.00 and 0.48; `copy_from_slice`
    0.91 to 0.99 and 0.59 to 0.61; `rep movsb` 0.81 to 0.97 and 0.59 to 0.63; `rep movsq` 0.85 to 0.98 and 0.60 to
    0.68; non-temporal stores 0.00 and 0.30 to 0.31; computing alone 0.00 and 0.20.
  * *Root cause:* On this core a string copy loads the target lines as plain stores do, so the extra copy only costs
    0.12 to 0.2 cycles a byte. Non-temporal stores remove the read, worth about 1.5 million cycles a frame for the
    luminance planes (half a percent of a film's cycles), but need `unsafe`, which the core crate forbids. Not
    measured on a slow core.
  * *Revisit criteria:* A store that does not read the line first in `fearless_simd` or another established crate, or
    a profile in which these writes wait for more than 3% of the cycles.

* **Making the 16-bit planes of a frame only when its stripe scan starts, counted with cycles.**
  * *Tried:* On 2027-01-02 a job for the pattern check held the decoded frame alone, about 3 MiB in HD, and not its
    two 16-bit luminance planes of 4 MiB each. The worker that scanned the frame converted it for both photometric
    models. This is the trial named in the entry on the second photometric model's luminance, which gives its
    processor time.
  * *Measured outcome:* Two one-minute passages of a 1080p feature film, a dense and a calm one, all six rule sets, 4
    threads, two rounds in turn with the program without the change, in the small parallel pass because of `--memory
    5GB`. Instructions +5.4% and +5.9%, cycles +3.0% and +2.5%, peak memory -327 and -335 MiB. The reports were the
    same. So the 3.5% and 9.7% more processor time of the single round before were too high, but the cost is real.
  * *Root cause:* Nearly every frame is scanned, so nearly every frame is converted a second time.
  * *What was kept in its place:* Only a frame that waits behind many others gives up its planes, and a scanned frame
    does ([ADR 0744](adr/0744-a-frame-far-back-in-the-pattern-queue-waits-without-its-planes.md)). That saves more and
    costs less than 1% of the cycles.
  * *Revisit criteria:* When converting a whole HD frame for both models takes less than 1 ms on one thread.

* **Fewer frames on their way through the pattern check, without shorter batches.**
  * *Tried:* On 2027-01-02 at most 48 or 40 frames in place of 64 between the batched pass and the detectors, with
    batches of up to 20 frames. Then, with batches of 12 frames, 38 in place of 48 frames, and batches of 10 frames
    with 32.
  * *Measured outcome:* A 580-second passage of a 1080p feature film, all six rule sets, 24 threads on 16 reserved
    processors, one run each, the same reports. The first pass peaked at 3,535 MiB with 48 frames and 3,539 MiB with
    40, against 3,551 and 3,598 MiB without the change. With batches of 12 frames it peaked at 3,268 MiB with 48
    frames and at 3,374 MiB with 38. Batches of 10 frames with shorter queues took it to 3,146 MiB, but cost 1 to 3%
    of the cycles on two one-minute passages with 16 threads.
  * *Root cause:* A count in the running program shows that the queue is full only at times, when one frame takes
    long. Most of the time 20 frames were in it, or 12 with the shorter batches. The two batches in work and the 32
    frames that the detectors keep behind the queue stay as they are.
  * *Revisit criteria:* When a count shows that frames waiting in this queue make up the highest use of the first
    pass.

* **A window of recent frames a third as long.**
  * *Tried:* On 2027-01-02 the frames kept for a short detailed replay got 32 in place of 96 bytes for each pixel,
    first without the count of the marked pixels beside the replay, then together with at most 40 frames in the
    pattern check.
  * *Measured outcome:* The same 580-second passage, threads and processors, one run each, the same reports. First
    pass 3,492 and 3,668 MiB, against 3,551 and 3,598 MiB without the change. With 40 frames it also took 143.0 s in
    place of 125.4 and 129.1 s. The replay after it peaked at 3,818 MiB, against 3,822 and 3,830 MiB.
  * *Root cause:* Not proven. The same frames are also held by the pattern check and the detectors while the first
    pass runs, so the window alone frees few of them.
  * *Revisit criteria:* When the pattern check and the detectors hold fewer frames than this window.

* **Fewer sets of worker buffers for three replay workers, and fewer shared maps.**
  * *Tried:* On 2027-01-02 the replay kept 6 or 4 sets of worker buffers in place of 12, and in two runs 3 shared map
    buffers in place of 6. A set holds the planes and edge lists for scanning one frame, about 50 MiB in HD. A set
    above the limit is made for its frame and freed.
  * *Measured outcome:* The same passage, threads and processors, the same reports. With 6 sets in two rounds the peak
    of the replay fell from 3,779 and 3,708 MiB to 3,319 and 3,254 MiB. But the replay took 498 and 489 core-s in
    place of 473 and 467, about 1.2% of the whole check, with 31 to 33 s of system time in place of 21 to 22 s and
    13.3 to 14.0 million page faults in place of 8.8 million. With 4 sets: 3,224 in place of 3,840 MiB, 506 in place
    of 458 core-s and 17.8 in place of 9.0 million page faults. With 3 shared maps and 12 sets the peak didn't fall
    (3,869 MiB).
  * *Root cause:* Up to 17 sets were in use at the same time, so each one above the limit was asked for and cleared by
    the system again for the next frame. The entry on a limit of 8 sets found the same.
  * *Revisit criteria:* When fewer frames are scanned at the same time. The limit can then follow their number.

* **Giving freed memory back to the system at once in the first pass too.**
  * *Tried:* On 2027-01-02 the delay after which mimalloc 3.7.3 gives freed pages back was 0 or 10 ms in the first
    pass, not 25 ms. In the replay it is 0 already ([ADR 0661](adr/0661-the-musl-programs-allocate-with-mimalloc.md)).
  * *Measured outcome:* The same passage, threads and processors, the same reports. With 0 ms, two rounds beside the
    program without the change: 3,608 to 3,420 MiB and 3,575 to 3,451 MiB, core-s 1,543 to 1,613 and 1,527 to 1,560,
    system time 41 to 61 s and 40 to 58 s, and in the first of them 15.2 to 23.6 million page faults. With 10 ms, one
    run: 3,595 MiB, no less than before.
  * *Root cause:* Each batch frees buffers that the next one needs, and the system clears every page it hands out
    again.
  * *Revisit criteria:* When the first pass causes fewer than 5 million page faults on ten minutes of HD, so that few
    buffers come and go.

* **Cleared pages from the system for new scan planes, so that rows without stripes take no memory.**
  * *Tried:* On 2027-01-02 new compact planes of the stripe scan and the planes of first and last frame numbers were
    asked for as cleared memory. The system backs such a page only once something is written to it.
  * *Measured outcome:* The same passage, threads and processors, one run each, the same reports: 2,916 against 2,827
    MiB in the first pass and 2,805 against 2,681 MiB in the replay, so no gain.
  * *Root cause:* The planes of frame numbers are written in full. The scan planes live through the whole pass, and
    after some frames each of their rows has held a stripe once.
  * *Revisit criteria:* For planes that are made new for each frame. For the detailed maps, a layout by tile could
    save more: of their pages, 37% hold anything on average.

* **Batches of at most 12 frames in the first pass, with shorter queues.**
  * *Tried:* On 2027-01-02 a batch of the first pass had at most 12 frames in place of 20, the queue in front of it 16
    in place of 24, and the pattern check 48 in place of 64.
  * *Measured outcome:* The reports were the same. 12 pieces of 50 seconds, spread evenly over the 1080p *Dominion*,
    all six rule sets, 24 threads on the whole Core Ultra 9 285, two rounds: the first pass took 64.4 s in place of
    62.0 s (+3.9%) and peaked at 3,010 MiB in place of 3,339 MiB. On 16 of the processors it had cost no time. The
    peak of the whole film didn't fall, because it comes from the replay.
  * *Root cause:* Not proven. The state of a band comes from memory once per batch, and with every processor at work
    the programs wait for memory the longest. Shorter batches also end more often with threads that have nothing to
    do.
  * *Revisit criteria:* When the replay holds less memory than the first pass. Then 12 frames save about 330 MiB for
    4% of its time. 10 and 8 frames cost 2% and 4% more on 16 processors.

### Compiler, target codegen and SIMD dispatch

* **Switching `[profile.release]` from `lto = "thin"` to `lto = "fat"` + `codegen-units = 1`.**
  * *Tried:* Built the release workspace with fat LTO and single codegen unit.
  * *Measured outcome:* `88.96 s` wall / `1,552.0 core-s` vs `88.62 s` / `1,548.8 core-s` on the
    1080p mini-suite (**`0.0%` speedup**) with noticeably longer release link times.
  * *Root cause:* `seizurecheck-core` already compiles as one codegen unit (ADR 0311), and
    `lto = "thin"` already captures the useful cross-crate inlining.
  * *Revisit criteria:* None left. Profile-guided optimisation gained nothing either, see the next entry.

* **Profile-guided optimisation of the Linux programs.**
  * *Tried:* On 2026-12-26 the musl program was built with `-Cprofile-generate` and atomic counters,
    trained on parts of *Tears of Steel* in 8 and in 10 bits, a public stroboscope clip and generated
    stripes, each under all six rule sets and under Ofcom, and built again with `-Cprofile-use`. FFmpeg
    stayed as it is.
  * *Measured outcome:* Two runs of each program in the order plain, profile, profile, plain, on reserved
    processors of a loaded machine. User time on 120 s of the 1080p *Dominion*, 16 threads: 390 s without
    and 400 s with the profile under all six rule sets (**2.5% slower**), 189 s and 193 s under Ofcom (2.0%
    slower). Three more 1080p and 720p clips were 2 to 6% slower on 8 threads, two 4K clips under Ofcom in
    one pass 1.5 and 2.8% faster. All reports were the same byte for byte.
  * *Cost:* 38 minutes on hosted runners in place of 8, with six runners for the training, and a profile of
    10 MB.
  * *Root cause:* Not examined.
  * *Revisit criteria:* After a compiler update that changes how profiles are used, or when a large part of
    the time is spent in code with many unpredictable branches.

* **Own memory functions in place of musl's, FFmpeg's memory from mimalloc, and glibc in place of musl.**
  * *Tried:* On 2026-12-27 four variants of the Linux x86-64 program were compared with the musl program,
    all with mimalloc 3.7.2. One had its own `memcpy`, `memmove`, `memset`, `memcmp` and `bcmp` in C with
    SSE2 instructions. In one FFmpeg took its memory from mimalloc too (its feature `override`), one had
    both changes, and one was linked against glibc.
  * *Measured outcome:* No clear gain. The first pass over three passages of the 1080p *Dominion*
    (24 threads, all six rule sets) took 35.4 s with musl. Over four rounds in changing order the others
    differed by -0.5 ± 0.6% (own functions), +1.1 ± 1.6% (FFmpeg on mimalloc), -0.8 ± 0.5% (both) and
    -0.7 ± 0.6% (glibc), each with one standard error. On hosted runners, with three public clips and 4
    threads, the program with both changes used 1.4, 0.7 and 2.3% less processor time than the musl one,
    and the program with glibc 2.5, 0.6 and 2.9% less. All reports were the same byte for byte, except for
    the version in the links of the glibc program's HTML, which was not built as a release.
  * *Cost:* C code of our own that every copy in the program would depend on, or a program that needs
    glibc on the user's system.
  * *Root cause:* The analysis calls these functions too little for them to matter. The one call that
    stands out is a comparison of 48 bytes with `==` in `run_all6_p1_parts` (`batch_all6.rs`). It reaches
    musl's `memcmp`, a loop over single bytes, 1.9 million times on a clip with fast cuts.
  * *Revisit criteria:* When a profile shows the C library's functions among the hot ones. The smallest
    step would be `bands::same` in place of that `==`, which may help musl on ARM64 too. Nobody has
    measured it.

* **Blanket `x86-64-v3` (`+avx2,+bmi1,+bmi2,+popcnt,+sse4.1,+sse4.2,+ssse3`) target probes.**
  * *Tried:* Two throwaway probes compiling the codebase with `-C target-cpu=x86-64-v3` /
    `+avx2,+bmi1,+bmi2,+popcnt,+sse4.1,+sse4.2,+ssse3,-fma` to measure the upper bound of portable
    runtime SIMD dispatch before investing in dispatch plumbing.
  * *Measured outcome:* Early probe yielded only `-2.8%` to `-3.9%` wall (`p1_cnt -14%` from
    hardware `POPCNT`, `cov -0.2%`, dense replay `-0.8%`, `photo` regressed); later warmed A-B-A
    probe on the 20-slice/mini-suite yielded only `-1.18%` wall (`-0.75%` CPU), with `p1b -2.43%`
    offset by regressions in `det` (`+5.42%`), `photo` (`+4.07%`), and `cov_full` (`+2.34%`).
  * *Root cause:* Hot kernels are either memory-bandwidth/branch/algorithm-bound or explicitly
    structured for 8-wide/16-byte SSE2 chunks and scalar table lookups; blanket AVX2 auto-vectorization
    adds gather/repack overhead and 256-bit execution pressure that nearly cancels hardware `POPCNT`/`BMI`.
  * *Tried again on 2026-12-27:* The whole musl program with all of our Rust code built for `x86-64-v3`, against
    the same program as released, to see whether a second Linux archive is worth it. On ten one-minute passages
    of a feature film in HD (all six rule sets, 24 threads on 16 reserved processors of the Core Ultra 9 285,
    four rounds in changing order) the whole check took 0.11 ± 0.34% less time and 0.20 ± 0.21% less
    processor time, as the mean over the passages with its standard error. The reports were the same byte for byte,
    also on the test videos and the public footage. One earlier run on a hosted runner had shown 3.7% less time.
  * *Revisit criteria:* Do not add portable runtime AVX2 dispatch unless core inner loops are
    explicitly redesigned around 256-bit wide SoA arithmetic without table gathers.
  * *Such a redesign of the pattern scan alone (not built):* a rough guess, not a measurement, is 1%
    to 2% of a calm frame on the Core Ultra 9 285, if only its 8 P-cores gain and its 16 E-cores
    don't.

* **Breaking branchless `u16` SIMD max-finding and fused mask-packing consolidation on baseline SSE2.**
  * *Tried:* Replaced a `u16` representation that lowered to branchless SSE2 maximum-finding, and
    separately fused multiple mask/packing passes into a single register-heavy loop.
  * *Measured outcome:* Regressed 10-clip all-six wall by `+0.46 s` (`u16` max) and slowed every
    clip (`+68.2 core-s` on opening clip for fused mask/packing) due to GPR/XMM spills.
  * *Revisit criteria:* Preserve narrow `u16`/16-byte branchless SIMD shapes on baseline SSE2 and
    verify disassembly whenever altering hot loop element widths.
