# Performance

How fast the analysis runs and how much memory it holds, how to measure it, and the figures of the
latest measurement. [ADR 0018](adr/0018-cpu-only-and-a-benchmark-instead-of-a-speed-target.md)
says why seizurecheck has a benchmark instead of a speed target.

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

`cargo xtask benchmark <base> <head>` compares two builds of both examples and fails when the head
takes more than 5/4 of the base's time on any measurement.
[ADR 0127](adr/0127-the-benchmark-fails-when-the-head-takes-a-quarter-longer-than-the-base.md)
says why. Each of 3 rounds runs every measurement with the base and then with the head, 30 frames
each, and the fastest time of each build counts: the whole time per frame of `analysis_speed`, and
the pattern check's part of it for `pattern_speed`. A machine with fewer than four processors runs
the four-thread measurements on one thread per processor. It prints a Markdown table of the
results.

| Example | What it analyses | Threads |
| --- | --- | --- |
| `analysis_speed` | all six rule sets, sRGB, still | 1 and 4 |
| `analysis_speed` | all six rule sets, sRGB, flashing | 1 |
| `analysis_speed` | all six rule sets, SDR video, pan | 1 and 4 |
| `analysis_speed` | all six rule sets, PQ 10 bit, flashing red | 1 |
| `pattern_speed` | uniform grey | 1 |
| `pattern_speed` | stripes, period 20 pixels | 1 |
| `pattern_speed` | binary noise per pixel | 1 and 4 |

The workflow `.github/workflows/benchmark.yml` runs it when started by hand,
`gh workflow run benchmark.yml --ref <branch>`, against `main` or the ref its `base` input names.
On a maintainer's machine, with the base checked out in a second worktree:

```sh
git worktree add ../seizurecheck-base main
for checkout in ../seizurecheck-base .; do
  (cd "$checkout" && cargo build --release --locked -p seizurecheck-core \
    --example analysis_speed --example pattern_speed)
done
cargo xtask benchmark ../seizurecheck-base/target/release/examples target/release/examples
```

Both builds need the options the benchmark passes, so the base must contain the benchmark's own
change.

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
| Release candidate `daf5e6e6` | 13m44.797s | 21.363 | 682.5 MiB | 24.78 GiB | 99.42% |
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

The unmodified CLI at `4db54443` requested JSON and HTML under all six rule
sets. The 24- and eight-thread runs read the MP4 from a RAM-backed filesystem.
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

### A reference rate for HD

[Itochu's HD test](https://itochu-cable-systems.jp/esb/category/useful/cambridge-research-systems/hfpa-desktop/2024/03/6972/)
measured about 15 minutes for HardingFPA Desktop 6.2.1 to check one hour of HD ProRes 422
under Ofcom on a Xeon E5-1620 v3. That rate would give 30 minutes for two hours. The test
doesn't give an exact frame rate or raster. *Dominion* uses H.264 and the machine here is
different. [Issue 694](https://github.com/martinfrancois/seizurecheck/issues/694) tracks
a comparable ProRes test.

In [Itochu's separate UHD test](https://itochu-cable-systems.jp/esb/category/useful/cambridge-research-systems/hfpa-desktop/2024/01/6946/),
one hour of 59.94p video took 38 minutes in SDR and 78 minutes in HDR on a Xeon W-2133.
The HD rate gives little guidance for those inputs.

To measure the cost of selecting all six rule sets, run the CLI twice on the same file
with both reports enabled. Add `--standard ofcom-annex-1` only to the second command.
On 6,512 frames from *Dominion*, one experimental build took 74.430 s for all six and
42.094 s for Ofcom alone. The extra rules added 77% on these excerpts. The sample covers
the first 100 seconds, 100 seconds starting at second 1,000 and 60 seconds starting at
second 700. Scene mix and the amount of detailed pattern analysis affect the ratio.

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

The largest parts of the memory now, at 30 frames per second, in bytes per pixel: 12 for the code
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
| Adjacent extrema of WCAG and of the four broadcast rule sets | the lowest and highest luminance since a turn, and the direction | 12, 20 before |
| Gradual red of WCAG and the four broadcast rule sets, single channel | a leg: origin (16 bits), two frames (32 bits each), the channel and one byte of flags | 12, 16 before |
| Gradual red, red share | two colours (3 times 16 bits each), three frames (32 bits each) and the phase | 28 |
| Gradual red, per reading, once it records a transition | seven origins with their frames, 8 bytes each | 56 |
| Counting, per stage, once it has seen a transition | 7 ring places and the last transition, 32 bits each, 11 places for NHK/JBA | 32, or 48, 8 more for Ofcom's leading edges |
| Admission, per counting stage | admitted transitions | 1 |
| Windows of WCAG and the Trace proposal | three integral images, shared | 12 |
| NHK/JBA's relaxed tier | strength of the newest runs (32 bits twice) and a flag | 9, twice with the count within 66 ms beside the turning points |
| Pattern detector, each | the frame map of the frame and of the frame before, the first and last showing, stripe moves, the track, the stillness stage's held polarity and three planes of grey codes, the axes a plateau claims | 38, 79 before |
| Pattern detectors, shared | chains of one direction and what each pixel keeps of the others ([ADR 0326](adr/0326-the-frame-map-is-built-one-direction-at-a-time.md)), the staging plane, returned flags, new tracks | 25, 6 before, 39 between ADR 0302 and ADR 0326; 4 more for joined dot rows once a lattice matches |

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
origins, and 9 for NHK/JBA's second relaxed tier. The pattern tests of 3840 by 2160 now peak at
1,733,944 and 1,959,928 kB, and the whole forest clip at 3840 by 2160 at 6,887 MiB in place of
5,242 MiB. Where pixels flash, the run rings of both readings add more: red flashes of SDR video
at 3840 by 2160 under all six peaked at 7,112 MiB in place of 4,597 MiB in `analysis_speed`.
[Issue 54](https://github.com/martinfrancois/seizurecheck/issues/54) collects what could take it
back.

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
