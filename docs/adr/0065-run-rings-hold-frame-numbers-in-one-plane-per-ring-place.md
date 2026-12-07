---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Run rings hold frame numbers in one plane per ring place

Narrowed by [ADR 0165](0165-a-failure-says-which-interpretations-it-rests-on.md): a run also
marks whether it started after a pause, so the frame number is shifted left by two and the highest
is 2^30 - 1, more than 99 days at 120 frames per second.

## Context and Problem Statement

Counting keeps, for every pixel, the direction of its last transition and its newest runs, each
with a direction and a time ([ADR 0044](0044-count-runs-of-transitions-in-a-half-open-second.md)).
A rule set with a limit of six transitions needs seven runs. Time is exact: a timestamp is an
integer count of a rational time base, and the edge of the one-second window must fall on the same
frame on every platform. A 1920 by 1080 frame has 2,073,600 pixels and a 3840 by 2160 frame four
times as many, so the bytes per pixel decide whether a laptop can analyse a video. How is the
per-pixel state of the counting stage stored and compared?

## Decision Drivers

* The window edge is exact at every frame rate and with variable frame timing.
* Memory per pixel.
* The flash area is measured at every frame, so that pass must be cheap.
* Code that decides a verdict must be easy to check by reading.
* `seizurecheck-core` forbids `unsafe`.

## Considered Options

* Frame numbers of 32 bits, one plane per ring place
* Frame numbers of 32 bits, one ring per pixel
* Ages of 16 bits, counted in frames
* Timestamps of 64 bits

## Decision Outcome

Chosen option: "Frame numbers of 32 bits, one plane per ring place", because it keeps every
comparison per pixel a comparison of two integers, costs 29 bytes per pixel, and lets the flash
area pass read one plane only.

* A clock numbers the frames from 1 and keeps the timestamps of the frames inside the longest
  interval any rule set asks about. Once per frame it turns each interval into "the oldest frame
  inside it", with exact integer arithmetic on the timestamps: closed for the lookback and the
  merge interval, half open for the counting window.
* A run is a 32-bit value: the frame number of its first member shifted left by one, plus one bit
  for the direction. Zero is an empty place. A video can have 2,147,483,647 frames, which is 276
  days at 90 frames per second, and the analysis refuses the frame after that.
* Place 0 of a ring is a pixel's newest run and place 6 its oldest. Each place is one plane over
  all pixels. A new run enters at place 0, the others each move one place on, and the oldest is
  dropped. A run that merges into an earlier one enters at place 0 too and drops the run it
  refreshes, so a ring is always in the order of its runs' frames.
* A pixel is in the flash area when the oldest place of its ring holds a run at or after the
  oldest frame of the counting window, because then all seven do. The pass reads that one plane.

### Consequences

* Good, because no per-pixel code handles a timestamp, a time base or a rounding question.
* Good, because the flash area pass costs one read of four bytes per pixel.
* Bad, because the counting stage of ISO can't share memory with the one of ITU-R and Ofcom: a
  merge changes which runs a ring holds. sRGB content under all three rule sets holds two sets of
  rings.
* Bad, because a new run writes to seven planes, which are seven places in memory.
* Neutral, because a rule set with a higher limit, such as the ten transitions of NHK/JBA, gets
  its own rings with eleven places, 45 bytes per pixel.

### Confirmation

`cargo run --release -p seizurecheck-core --example analysis_speed` prints the time per frame and the
peak memory for 1920 by 1080 frames. The threshold tests in
`crates/seizurecheck-core/tests/flash/frame_rates.rs` put the seventh transition on both sides of the
window edge at 24, 25, 30,000/1,001, 30, 50 and 60 frames per second, and
`analyzer.rs` has `timestamps_at_both_ends_of_their_range_are_analysed`.

## Pros and Cons of the Options

### Frame numbers of 32 bits, one plane per ring place

Seven planes of 32-bit runs and one plane of last directions, 29 bytes per pixel.

* Good, because of the cheap flash area pass.
* Good, because a plane splits into rows without any copying, which work on horizontal bands
  needs later.
* Bad, because of the seven writes per new run.

### Frame numbers of 32 bits, one ring per pixel

One record per pixel with seven runs and the last direction, 32 bytes with padding.

* Good, because a new run touches one place in memory.
* Bad, because the flash area pass walks all 32 bytes of every pixel's record through the cache
  at every frame, where the plane of the oldest place has four.
* Neutral, because it was not built, so the difference is not measured.

### Ages of 16 bits, counted in frames

Each place would hold how many frames ago its run started, 15 bytes per pixel.

* Good, because it halves the memory.
* Bad, because either every age of every pixel is raised at every frame, or ages are stored
  against a base that wraps around, and stale places must be swept before they wrap. Both are
  hard to check by reading in the code that decides a verdict.

### Timestamps of 64 bits

Each place would hold the presentation timestamp of its run, 57 bytes per pixel.

* Good, because no clock is needed.
* Bad, because of twice the memory, and a multiplication of wide integers per comparison where
  the time base does not divide a second.

## More Information

Bytes per pixel at 30 frames per second: 12 per photometric model for the luminance of the newest
frame, the frame before and the buffer the next frame is written to; 1 per detection stage; 29 per
counting stage. sRGB content under ITU-R, Ofcom and ISO together has one photometric model, one
detection stage and two counting stages: 71 bytes per pixel, 147 MB for 1920 by 1080. SDR video has
two photometric models, two detection stages and three counting stages: 113 bytes per pixel,
234 MB. A higher frame rate adds 4 bytes per photometric model for each further frame inside
66 ms.

Measured with the example above, in a release build of Rust 1.99.1 on one core of an x86-64
machine shared with other work, one run of 150 frames of 8-bit packed R'G'B' at 1920 by 1080 and
30 frames per second. "Still" is one grey, "flashing" alternates black and white frames, "noise"
is new random samples in every frame. The peak memory includes the 12 MB frame being analysed.
The example prints it in kibibytes. The table shows megabytes of a million bytes, and each cell
is the highest peak of the row's runs. A second run on the same machine gave times within 10% of
these.

| Content | Rule sets | Still | Flashing | Noise | Peak memory |
| --- | --- | --- | --- | --- | --- |
| sRGB | ITU-R | 7.9 ms | 14.8 ms | 25.9 ms | 109 MB |
| sRGB | ITU-R and Ofcom | 7.6 ms | 13.9 ms | 25.0 ms | 109 MB |
| sRGB | ISO | 7.5 ms | 16.2 ms | 27.0 ms | 110 MB |
| sRGB | all three | 8.4 ms | 22.7 ms | 36.4 ms | 165 MB |
| SDR video | all three | 15.8 ms | 36.5 ms | 61.5 ms | 274 MB |

Photometry is most of the time of a still picture. The analysis runs on one thread. Work on
horizontal bands, which
[ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md) allows, is not
built, so nobody has measured what it gains.
