---
status: accepted
date: 2026-12-24
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# What the flash stages still hold per pixel, and why

Narrowed by [ADR 0680](0680-groups-of-frames-count-windows-of-up-to-44-frames-in-bit-slices.md): where the
width of the picture is a multiple of 64, a counting stage keeps bit slices above 26 frames per second and
does not unpack its ring while frames are analysed in groups.

## Context and Problem Statement

[Issue 54](https://github.com/martinfrancois/seizurecheck/issues/54) asks that the pattern tests
`uhd-period-6` and `uhd-period-8` each peak below 1 GB under ITU-R BT.1702-3, Ofcom and ISO 9241-391,
and that the flash stages hold less per pixel or a record says why they need the rest.
[ADR 0302](0302-a-3840-by-2160-analysis-under-the-pattern-rule-sets-stays-above-1-gb.md) recorded
1.25 and 1.48 GB and called 1 GB out of reach.

Measured again on 25 December 2026 on version 0.6.0, the two tests peak at 541 and 802 MB under those
three rule sets. With NHK/JBA, as the tests themselves analyse, they peak at 757 and 1,018 MB. The change of
[ADR 0570](0570-pixels-that-turned-together-share-one-red-history.md) is in these figures and does not
move them, because the stripes hold no red. Which allocations of the flash stages are left, and should
this issue take more of them away?

## Decision Drivers

* Every report stays the same byte for byte.
* A change for memory may make the analysis up to about 1% slower
  ([ADR 0323](0323-the-code-values-of-8-bit-video-are-kept-in-8-bits.md)).
* A part is worth changing where it is large in a measurement.

## Considered Options

* Share the red histories and record the rest
* Also keep the run rings packed above 26 frames
* Also keep the red share and the single-channel leg in fewer bytes

## Decision Outcome

Chosen option: "Share the red histories and record the rest", because both tests are below the limit
of the issue, and each of the other parts is read or written for every pixel of a frame, so a change
of its layout needs its own measurement of time.

On the still stripes of `uhd-period-8`, under the four rule sets with a pattern rule, the flash
stages and the photometry before them hold 49 of the 113 bytes per pixel that the analysis allocates:

| Part | Bytes per pixel | Why it is needed |
| --- | ---: | --- |
| Turning points of luminance, two detection stages | 16 | The lowest and the highest luminance since a turn. A later frame can turn against either |
| Newest strong run for NHK/JBA's relaxed tier, two stages | 8.25 | The tier allows more flashes only while they are gentle. Written also where nothing flashes |
| Luminance before the newest run for that tier, two stages | 8 | The strength of a run is measured from it. Reserved, but written only once pixels flash: on these stripes its pages take no memory |
| The luminance NHK/JBA's transitions are measured from, two stages | 8 | The relaxed tier compares it with the strength of a run |
| Luminance and saturated-red flags of the newest frame | 5 | Every detection stage reads them |
| Transitions of four detection stages | 4 | Each stage has its own critical difference |

The 81 bytes that the issue lists were 24 for the turning points, 40 for gradual red, 8 for
transitions and origins, and 9 for the relaxed tier. The turning points now take 16. The 40 of
gradual red are gone on this content, because their planes wait for the first red.

Where the whole picture flashes red, under all six rule sets on SDR video at 1920 by 1080 and 30
frames per second, the analysis allocates 750 bytes per pixel. The largest parts:

| Part | Bytes per pixel |
| --- | ---: |
| Run rings of the counting stages, unpacked | 320 |
| Newest run and packed starts of each counting stage | 96 |
| Red histories, two counts of seven transitions | 8 and the table, 112 before ADR 0570 |
| Starts beyond the packed ones, for each counting stage | 24 |
| Leading edges, in the counting stages that have them | 48 |
| Turning points of the red share, two photometric models | 44 |

A red count holds no plane before the first frame with enough transitions for it. Only two counts
had such a frame on this clip.

A counting stage keeps the starts of its runs as bits of one 32-bit word, 26 frames back from the
newest. A window of one second is longer than that above 26 frames per second. The stage then holds
every place of its ring as a frame number, 24 bytes per pixel for seven places and 40 for eleven. It
does the same where runs merge or leading edges count.

### Consequences

* Good, because both tests are below 1 GB under the three rule sets of the issue, `uhd-period-8` by a
  fifth.
* Bad, because with NHK/JBA `uhd-period-8` stays 2% above 1 GB. NHK/JBA adds 26 bytes per pixel, 16 of
  them for its relaxed tier and for the luminance its transitions are measured from.
* Bad, because the run rings stay the largest part of the memory on flashing content.

### Confirmation

The figures come from a program outside the repository that analyses the tests' frames as
`tests/pattern/support.rs` does and the generated clips of `seizurecheck-testgen`. It reads the peak
resident set from `/proc/self/status`, records where each allocation of 256 KiB and more was made and
reads from `/proc/self/pagemap` which of its pages are in memory.
Four threads, the `dev` profile, `MALLOC_MMAP_THRESHOLD_=131072` as `cargo test` sets it.
[Performance](../performance.md#memory-per-pixel) lists every plane.

## Pros and Cons of the Options

### Share the red histories and record the rest

The option chosen, described above.

* Good, because the histories were the largest part that is read only where many pixels turn at once.
* Bad, because flashing content still takes several times the memory of still content.

### Also keep the run rings packed above 26 frames

A second word per pixel would hold the starts of 58 frames, enough for a window at 50 frames per
second.

* Good, because it could replace most of the 320 bytes per pixel.
* Bad, because every update and every count of the packed form would read that word, also where the
  short form is enough today. Nobody has measured what that costs.
* Bad, because the merge rule and the leading edges read runs before the window, so they need a packed
  form of their own.

### Also keep the red share and the single-channel leg in fewer bytes

The red share takes 22 bytes per pixel for each photometric model of 8-bit video.

* Good, because the planes are the same size on any flashing red content.
* Bad, because frame numbers of 16 bits need a pass over every pixel each time their base moves, and
  the colours are needed in full for the chromaticity difference.
