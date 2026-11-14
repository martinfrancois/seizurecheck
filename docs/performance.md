# Performance

How fast the analysis runs and how much memory it holds, how to measure it, and the figures of the
latest measurement. [ADR 0018](adr/0018-cpu-only-and-a-benchmark-instead-of-a-speed-target.md)
says why psecheck has a benchmark instead of a speed target.

## How to measure

The `analysis_speed` example of `psecheck-core` analyses generated frames and prints, per run, the
time per frame, the frames per second that time allows, how many rule sets failed, and the most
memory the process held during the run. Build it in release mode, in the CI container so that the
compiler is the pinned one:

```sh
ci/run cargo build --release -p psecheck-core --example analysis_speed
ci/run /var/cache/psecheck/target/release/examples/analysis_speed "all six" --content sRGB --frames 60 --repeat 3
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

The time per frame leaves out the time to draw the generated frame, so it is the analysis alone.
The peak memory is the process's peak resident set as Linux reports it, in KiB (printed as `kB`),
reset before each line. It includes the frame being analysed. The tables below give it in MiB, and
in bytes per pixel of the frame.

The pictures, from `psecheck-testgen`'s `workload` module:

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

## Guards

A change that makes the analysis faster must leave every result as it is. Two tests pin the
results of all six rule sets as SHA3-256 digests:

- `crates/psecheck-core/tests/flash/result_digest.rs`, on Trace's test media at 30 frames per
  second in sRGB;
- `crates/psecheck-core/tests/flash/generated_digest.rs`, on generated frames that show the four
  pictures that change at once, in sRGB, SDR video at 8 and 10 bits, PQ and HLG, at 25,
  30,000/1,001, 30, 50, 60 and 144 frames per second, and with frames that come closer together in
  the middle.

The same file checks that each rule set finds alone what it finds together with the other five, so
that work the rule sets share can't change a result.

## Machine

The figures below were measured on an Intel Core Ultra 9 285 with 24 cores and 30 GB of memory,
shared with other work, in the CI container image with Rust 1.99.1. The analysis ran on one
thread. Each figure at 1920 by 1080 is the fastest of 3 runs of 60 frames at 30 frames per second,
under all six rule sets, and each at 3840 by 2160 the fastest of 2. A load average near or above 24
means other work took processors away from the runs, so those figures are slower than the code.

## Figures

### Before the performance work

These figures are for the analysis of commit `56331e0` of `main`. The example and the pictures of
this page were added later, with no change to the analysis, and measured it. 1920 by 1080, load
average 5.7 to 7.5:

| Content | Still | Flashing | Flashing red | Noise | Pan | Peak memory | Per pixel |
| --- | --- | --- | --- | --- | --- | --- | --- |
| sRGB | 25.4 ms | 123.5 ms | 241.2 ms | 358.6 ms | 78.8 ms | 669 to 722 MiB | 338 to 365 bytes |
| SDR video | 39.2 ms | 146.5 ms | 328.4 ms | 470.9 ms | 98.0 ms | 811 to 872 MiB | 410 to 441 bytes |
| PQ 10 bit | 29.0 ms | 134.8 ms | 261.8 ms | 478.5 ms | 91.9 ms | 726 to 779 MiB | 367 to 394 bytes |

The same commit at 3840 by 2160, load average 9.7 to 27:

| Content | Still | Flashing | Flashing red | Noise | Pan | Peak memory | Per pixel |
| --- | --- | --- | --- | --- | --- | --- | --- |
| sRGB | 176.5 ms | 671.4 ms | 1,171.3 ms | 1,436.2 ms | 362.4 ms | 2,668 to 2,882 MiB | 337 to 364 bytes |
| SDR video | 222.7 ms | 829.3 ms | 1,643.6 ms | 1,951.4 ms | 423.7 ms | 3,243 to 3,472 MiB | 410 to 439 bytes |
| PQ 10 bit | 124.8 ms | 590.7 ms | 1,132.4 ms | 2,061.4 ms | 933.6 ms | 2,876 to 3,097 MiB | 364 to 391 bytes |

The bytes per pixel differ by less than 1% between the two sizes, so the memory grows with the
pixels. For 4 times the pixels, the times at 3840 by 2160 are 4 to 7 times those at 1920 by 1080,
and 10 times for the pan on PQ content, which ran at a load average above 20. In the tables after the
memory work below, the same build of `main` took 2.9 to 3.5 times as long at 3840 by 2160, at a load of 5.6 to
6.8, as at 1920 by 1080, at a load of 9 to 12. The load moves these ratios more than the size
does, so only times measured in turn in one table compare.

### After the memory work

The fastest of 3 runs of each build in turn, `main` and then the build with all three memory
changes, so that both saw the same load, 9 to 12:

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

At 3840 by 2160, the fastest of 2 runs of each build in turn, at a load of 5.6 to 6.8:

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
11:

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
and, once a counting stage has seen a transition, 29 for its rings of seven places or 45 for
eleven, plus 1 for the transitions it admitted, and 8 for the strength of the newest runs where
NHK/JBA measures its relaxed tier. The frames the synchrony gate of the Trace proposal holds back
and the integral images of the windows come on top.
