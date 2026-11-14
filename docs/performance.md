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
and 10 times for the pan on PQ content, which ran at a load average above 20.
