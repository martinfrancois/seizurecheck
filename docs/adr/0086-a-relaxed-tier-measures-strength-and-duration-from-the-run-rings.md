---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A relaxed tier measures strength and duration from the run rings

Narrowed by [ADR 0165](0165-a-failure-says-which-interpretations-it-rests-on.md): the tier also
keeps, per pixel, whether its newest strong run started after a pause, one byte more, so that the
lenient reading of the direction is exact once the ring has dropped that run.

## Context and Problem Statement

[ADR 0050](0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md) reads rule
1 (3) of the NHK/JBA guideline as a relaxed tier: while more than a quarter of the frame has more
than 3 flashes within one second, the video fails when more than a quarter has more than 5, when
more than a quarter has a run stronger than 40 cd/m2, or when the state lasts more than 2 seconds
"from the first transition of its first second to the latest transition". On HDR content with a
darker state of 160 cd/m2 or more, a quarter of the darker state takes the place of the
40 cd/m2. A run's strength is
"the largest difference between the luminance before its first member and any member". The
analysis keeps, per pixel, the first frames of its newest runs in a ring
([ADR 0065](0065-run-rings-hold-frame-numbers-in-one-plane-per-ring-place.md)) and nothing about
their strength. Three points are open. Which luminance is "before" the first member of a run?
Which transition is the first of the first second when a pixel had more of them than its ring
keeps? And what does the analysis keep per pixel to answer both?

## Decision Drivers

* The limits are the guideline's, and the reading is the one of ADR 0050. This record adds no
  limit.
* A pass must hold under the exact reading. Where the analysis can't tell, it leans strict
  ([ADR 0015](0015-four-step-procedure-for-interpretations.md), step 2).
* Memory per pixel decides whether a laptop can analyse a video (ADR 0065).
* The rule sets without a tier cost what they cost before.
* Every limit has a test on both sides.

## Considered Options

* Strength from the luminance a transition is measured against, duration from eleven-place rings,
  a full ring dated from the start of the second
* The same, with a full ring dated from its oldest run
* A ring place for every frame of one second
* Strength from the frame before the first member

## Decision Outcome

Chosen option: "Strength from the luminance a transition is measured against, duration from
eleven-place rings, a full ring dated from the start of the second", because it answers every
question of the tier from what detection and counting already hold plus 12 bytes per pixel, and
the one case it can't measure exactly can only turn a pass into a fail.

The tier reads the detection and the luminance of the frame that is being counted, so it needs a
rule set that counts every transition as its frame arrives, on the whole frame. The analysis
refuses any other combination
([ADR 0087](0087-a-failure-names-the-limit-it-breaks-and-a-pass-through-a-tier-is-a-warning.md)).

* **The luminance before a run.** A transition is the newest luminance against an earlier sample
  inside the lookback: the lowest low before a rise, the highest high before a fall
  ([ADR 0043](0043-a-transition-reaches-the-critical-difference-within-66-ms.md)). That earlier
  sample of a run's first member is the luminance before the run. The detection stage of a rule
  set with a tier keeps it for every transition of the newest frame.
* **The strength of a run.** Per pixel, the tier keeps the luminance before its newest run. At
  every later transition of the same run it compares the newest luminance with that value. A
  change above the tier's strength limit marks the run as strong. Where the limit depends on the
  darker state, as it does for PQ and HLG content, the darker state is the lower of those two
  luminances.
* **A strong run within the second.** Per pixel, the tier keeps the first frame of its newest
  strong run. Runs are dated by their first member
  ([ADR 0044](0044-count-runs-of-transitions-in-a-half-open-second.md)), so the pixel has a strong
  run within the counting window exactly when that frame is inside it.
* **The first transition.** At the first frame at which the flash area is over the area limit,
  the duration starts at the oldest run inside the counting window that the rings of the pixels
  of the flash area hold. A ring holds eleven runs, one more than the tier's ten transitions.
  When all eleven places of a pixel hold runs inside the window, the pixel may have had more in
  it, and the duration starts at the first frame of the window. A result then lists the
  interpretation `relaxed-duration-from-the-start-of-the-second`.
* **The latest transition.** The duration ends at the latest frame at which a pixel of the flash
  area started a run, while the flash area stays over the area limit.
* **The comparison.** The two frame times are compared with the tier's 2 seconds by
  cross-multiplying timestamps and the time base. Exactly 2 seconds stay within the tier.

The four-step procedure for the full ring: no published source says how to date flashing that is
faster than 5 flashes per second on part of the screen (step 1). On the 150 Trace videos the
reference set holds today, dating a full ring from its oldest run or from the start of the second
gives the same verdicts, failures and warnings, so the stricter one stands (step 2).

### Consequences

* Good, because a pass under this rule set is a pass under the exact reading of ADR 0050.
* Good, because a run in several steps is as strong as its whole change, also when a later step
  is outside the lookback of the first.
* Good, because the five rule sets without a tier keep their detection and their seven-place
  rings.
* Bad, because flashing can fail for its duration up to one second early. That needs pixels with
  more than eleven runs within one second on no more than a quarter of the frame, since more of
  them fail for the flash limit of the tier, and other pixels that bring the flash area over the
  quarter.
* Bad, because the rule set adds 59 bytes per pixel to an analysis under the five others, 122 MB
  for a 1920 by 1080 video: 45 for its rings and 1 for the transitions they admit, 1 and 4 for
  its transitions and the luminance they are measured against, and 8 for the strength of its
  runs.
* Bad, because the five other rule sets take about a tenth to a quarter longer than before on
  frames in which every pixel flashes, for a reason that four measured attempts did not find.
  The numbers are under "More Information".
* Neutral, because a slow change that never reaches the critical difference within the lookback
  is no member of a run, so it adds nothing to a run's strength. That follows ADR 0043.

### Confirmation

`crates/seizurecheck-core/tests/flash/nhk_jba/relaxed_tier.rs` holds the tests: a change of exactly
40 cd/m2 and one unit above, a run in two steps, a strong flash inside and outside the second,
exactly two seconds and one frame more, a pause, and flashing faster than the rings hold, which
is dated from the start of its first second. `hdr.rs` in the same directory has the strength
limit on PQ and HLG content, on both sides of 40 cd/m2 and of a quarter of the darker state.
`frame_rates.rs` in the same directory has the two seconds at 24, 30,000/1,001 and 60 frames per
second and a run over two frames at 60 frames per second.
`cargo run --release -p seizurecheck-core --example analysis_speed` measures time and memory again.

## Pros and Cons of the Options

### Strength from the luminance a transition is measured against, duration from eleven-place rings, a full ring dated from the start of the second

Detection keeps what each transition is measured against, the tier keeps two values per pixel,
and the rings that count to eleven also date the flashing.

* Good, because the only state it adds is 12 bytes per pixel.
* Good, because the error of a full ring is on the strict side.
* Bad, because a pixel with exactly eleven runs within the second is dated from the start of the
  second although its ring holds its first run.

### The same, with a full ring dated from its oldest run

The duration starts at the oldest of the eleven runs a ring holds.

* Good, because every date is the frame of a transition.
* Bad, because a pixel with more than eleven runs within the second is dated too late, by up to
  one second, so flashing that lasts more than 2 seconds can pass.

### A ring place for every frame of one second

A ring holds as many runs as one second has frames, so it never loses a run of the window.

* Good, because the duration is exact.
* Bad, because the ring has 60 places at 60 frames per second: 241 bytes per pixel in place of
  45, about 400 MB more for one 1920 by 1080 video.
* Bad, because the memory need depends on the frame rate.

### Strength from the frame before the first member

The luminance before a run is the pixel's luminance at the frame before the run's first member.

* Good, because it needs no value from detection.
* Bad, because a rise in two steps that are each below the critical difference has its first
  member at the second step, when the change from the frame two back reaches the critical
  difference. The frame before is then partway up, and the run measures weaker than it is.

## More Information

Measured with `cargo run --release -p seizurecheck-core --example analysis_speed` on 14 November 2026
in the project's container on an x86-64 Linux machine, one thread, 150 frames of 1920 by 1080 at
30 frames per second. The pictures are the ones of
[ADR 0067](0067-red-detection-keeps-code-values-and-measures-chromaticity-on-demand.md). The
machine ran other work, so the commit before this rule set existed and this change were measured
in turn, two or three times each, and each cell holds the lowest time. Where a cell has two
values, the first is the commit before. Both ran with glibc's mmap threshold at 128 KiB, as
`.cargo/config.toml` sets it
([ADR 0089](0089-the-flash-tests-analyse-within-a-memory-limit.md)). The peak memory includes the
12 MB frame being analysed. The example prints it in kibibytes, and the table shows megabytes of
a million bytes.

| Content | Rule sets | Still | Flashing | Flashing red | Noise | Peak memory |
| --- | --- | --- | --- | --- | --- | --- |
| sRGB | ITU-R | 10.2, 10.5 ms | 18.7, 20.7 ms | 53.3, 56.4 ms | 51.3, 52.8 ms | 212, 212 MB |
| sRGB | NHK/JBA | 9.5 ms | 38.6 ms | 73.2 ms | 79.6 ms | 270 MB |
| sRGB | the five others | 16.5, 18.2 ms | 61.8, 78.3 ms | 168.1, 181.9 ms | 237.0, 248.2 ms | 623, 623 MB |
| sRGB | all six | 21.0 ms | 105.5 ms | 216.2 ms | 288.3 ms | 745 MB |
| SDR video | the five others | 25.4, 25.3 ms | 82.8, 88.5 ms | 224.6, 232.0 ms | 288.0, 292.6 ms | 782, 782 MB |
| SDR video | all six | 27.6 ms | 116.4 ms | 256.7 ms | 340.6 ms | 905 MB |
| PQ, 10 bit | the five others | 20.0, 22.6 ms | 77.4, 92.1 ms | 176.9, 204.3 ms | 313.3, 330.2 ms | 687, 687 MB |
| PQ, 10 bit | all six | 20.7 ms | 114.1 ms | 218.3 ms | 389.4 ms | 807 MB |
| HLG, 10 bit | all six | 22.2 ms | 114.3 ms | 228.4 ms | 327.8 ms | 808 MB |


Bytes per pixel at 30 frames per second, next to the 18 for the code values and the 15 per
photometric model of ADR 0067: 1 per detection stage, 4 more for a detection stage that keeps the
luminance its transitions are measured against, 29 per counting stage with seven ring places, 45
for the one with eleven, 1 per counting stage for the admitted transitions of a frame, and 8 for
the strength of the runs. The rule set alone needs 123 bytes per pixel on sRGB content, where
ITU-R BT.1702-3 alone needs 95. Next to ITU-R BT.1702-3, or next to all five, it adds 59, because
its red stages are shared.

The measured peaks agree: all six rule sets hold 122 MB more than the five others on sRGB
content and on SDR video, which is 59 bytes for each of the 2,073,600 pixels, and 120 MB more on
PQ content, which is 58. The rule set alone holds 58 MB more than ITU-R BT.1702-3 alone, 28 bytes
per pixel.

All six rule sets take up to 1.35 times as long as the five others. The largest step is on the
picture in which every pixel flashes, 78 to 106 ms on sRGB content, where the rule set records a
run and its strength for every pixel at every frame. On a still picture the step is 3 ms or
less.

The five other rule sets take longer than before this change where pixels flash: 62 to 78 ms on
sRGB content, 83 to 89 ms on SDR video and 77 to 92 ms on PQ content with every pixel flashing,
and 18.7 to 20.7 ms for ITU-R BT.1702-3 alone. Their still pictures are within 2 ms. Four changes
were tried against the 2 ms of ITU-R BT.1702-3 alone, each measured in turn with the commit
before: the asked ring places kept outside the loop over the pixels, the scan for the flash area
inlined, a detection function that does not keep the luminance a transition is measured from,
and the test of the critical difference marked for inlining. None changed the time, so none is
in the code, and the cause is not known.

The reading for HDR content changes limits and keeps nothing more per pixel. On PQ and HLG
content the rule set detects transitions with the limits of ITU-R BT.1702-3, so the two share
one detection stage when they are analysed together, and the rule set then adds 58 bytes per
pixel.
