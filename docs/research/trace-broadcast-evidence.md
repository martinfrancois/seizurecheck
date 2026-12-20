# Evidence for eight broadcast Trace dispositions

[ADR 0287](../adr/0287-the-eight-broadcast-trace-videos-keep-their-measured-failures.md) accepts
these eight project dispositions under ADR 0256, for ITU-R BT.1702-3, Ofcom Annex 1 and the
ISO 9241-391. Original expectations remain unchanged. This is not a ruling by a
publisher. The Trace-rule members of the same patterns are in the
[timing evidence](trace-timing-evidence.md) and the [kind-only evidence](trace-kind-only-evidence.md).

## The two readings

Under the reading of neighbouring frames, a change counts when two frames next to each other
differ by the critical difference. Under the applied reading, a change counts when a pixel
reaches the critical difference at most 66 ms after the first frame that shows the change, so at
30 fps it may take two frames
([ADR 0194](../adr/0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md)).
The eight listed results follow from the first.

This page gives the evidence against the reading of neighbouring frames. Whether a change that
takes longer than 66 ms counts under the broadcast rule sets was the question of
[issue 181](https://github.com/martinfrancois/seizurecheck/issues/181).
[ADR 0325](../adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md)
answered it: for flash transitions, those rule sets also count a change between turning points,
however long it takes, beside the 66 ms. NHK/JBA scene changes keep the 66 ms. ADR 0194
measured bounds of 67, 100, 200 and 1,000 ms, and each fails the same luminance videos as the
applied reading, so the answer does not move these dispositions.

An excursion on this page is one rise of a pattern above its background and the return to it.
The texts call it a flash when both changes reach the critical difference. The two readings
disagree on whether they do.

## How the lists were made

| Finding | Source | Mark |
| --- | --- | --- |
| The Trace Center publishes four repositories. None holds a tool that analyses a video | `gh api users/traceRERC/repos`, read 2026-11-29: `oak-open-access-kiosk`, `prototype-help-text`, `pse-test-media`, `pseGuidelines` | VERIFIED |
| A luminance pattern's letter states the intent: `l` is to "pass luminance threshold (0.1 RL)", `y` has "only one flash in the sequence below threshold (0.1 RL)" | [`lum_flash_patterns/rel_lum/README.md`](https://github.com/traceRERC/pse-test-media/blob/ef78542aad496827f25064f57aaf13d6a741ba75/lum_flash_patterns/rel_lum/README.md) | VERIFIED |
| The patterns numbered 03n are "multi-step flashes where each step does/doesn't exceed luminance threshold" | the same README | VERIFIED |
| `fl` is to "pass the red thresholds with delta u'v' just less than 0.2 for at least one flash", and `p` is to pass | [`combo_flash_patterns/30fps/README.md`](https://github.com/traceRERC/pse-test-media/blob/ef78542aad496827f25064f57aaf13d6a741ba75/combo_flash_patterns/30fps/README.md) | VERIFIED |
| Each of the eight definitions states one expected result for all five rule-set keys | `expected_result` in `video_creation/<set>/<video>.json` | VERIFIED |
| The authors found and fixed patterns with one transition too many before | [pse-test-media issue 31](https://github.com/traceRERC/pse-test-media/issues/31) | VERIFIED |

The threshold of 0.1 is held against each step between neighbouring frames. Every excursion of
`l034` peaks 0.1976 of the peak luminance above its background, so "pass luminance threshold" is
true of its steps and not of its excursions. The lists apply this one rule of construction to
every rule set.

## What the rule texts measure

| Text | What it says about a flash | Mark |
| --- | --- | --- |
| ITU-R BT.1702-3, Annex 1, Guideline 1 | "a pair of opposing changes in luminance", with "a difference of 20 cd/m2 or more between the screen luminance of the darker and the brighter images" | VERIFIED |
| ITU-R BT.1702-3, Annex 1, Guideline 1 | "Irrespective of luminance, a transition to or from a saturated red is also potentially harmful." No distance and no definition of the red | VERIFIED |
| ITU-R BT.1702-3, Annex 3 | The measurement specification needs further study. It names no sampling step | VERIFIED |
| Ofcom Annex 1, paragraph 3 and the notes of its luminance appendix | A pair of opposing changes "of 20 candelas per square metre (cd.m-2) or more", measured between the darker and the brighter image. A spot photometer can take the measurement | VERIFIED |
| ISO draft of 2014, clauses 3.1 and 5.2.1 | A flash is a pair of opposing changes of 20 cd/m2 or more with the darker image below 160 cd/m2. No time and no neighbouring frames | VERIFIED on the draft |
| ISO draft of 2014, clause 6.2 | The example flow charts ask whether a pair of opposing changes exceeds the size, area and count limits. They hold no sampling step | VERIFIED on the draft |
| ISO draft of 2014, clause 5.2.3 | A red flash is a change between a saturated red and a colour more than 0.2 away on the CIE 1976 diagram. No time and no sampling | VERIFIED on the draft |

No text limits the comparison to frames next to each other, and none says how long a change may
take. The ISO rows restate the draft and quote nothing
([ADR 0011](../adr/0011-standards-texts-stay-out-of-the-repository.md)). The published text,
ISO 9241-391:2016, read on 2026-12-07, has the same limits in 3.1, 5.2.1, 5.2.3 and 6.2, with the
items of 5.2.1 and 5.2.3 lettered a) to c), and names no time and no sampling step either; 5.2.3
adds a note that a larger colour difference can raise the response
([ADR 0351](../adr/0351-the-iso-rule-set-follows-the-published-2016-text.md)).

## What the authors and the analysers say

| Finding | Source | Mark |
| --- | --- | --- |
| "No guidelines specify the timeframe over which a flash transition may occur." Multi-frame transitions "would not be caught by algorithms that only looked at luminance differences between adjacent frames" | [Jordan and Vanderheiden 2024](https://doi.org/10.1145/3694790), section 6.4.1 | VERIFIED |
| With PEAT, "two-frame transitions fail and three-frame transitions do not". PEAT "uses an earlier version of the HardingFPA analysis engine" | the same paper, section 6.4.1 and its survey of tools | VERIFIED |
| "There is no experimental data specific to PSE available for choosing a flash transition duration." The 66 ms are proposed "As an initial working value" | the same paper, section 6.4.1 | VERIFIED |
| The standards leave open "the qualifying duration (number of frames) over which a single flash transition may evolve" | [Jordan 2025](https://doi.org/10.1007/978-3-031-93848-1_7), section 3.4 | VERIFIED |
| Harding FPA "identifies a transition of at least 20cd/m2 at pixel level after compensation for motion and noise and then searches for an opposing transition" | [Harding FAQ](https://www.hardingfpa.com/technical-support/how-to-interpret-hardingfpa-results/) | VERIFIED |
| IRIS adds up frame-to-frame differences of one sign until the sign changes, so a change may take several frames | `src/Flash.cpp` of [IRIS](https://github.com/electronicarts/IRIS) at `d96978ac` | VERIFIED |
| What the current Harding FPA gives on these eight videos | not run: the analyser is proprietary | UNVERIFIED |

The analysers are practice, not the text of a standard. They support the decision and do not carry
it.

## The luminance of the excursions

The table gives each excursion of `y033` and `l034`, and the disputed one of `y036` and `y038`,
from the sRGB greys of its CSV, on a screen with white at 200 cd/m2. Rows are one-based CSV rows.
Steps are in cd/m2. The luminance sum adds the luminance above the background over the frames of
the excursion, in cd/m2 times frames. "Counted" says which of its two changes the reading of
neighbouring frames counts.

| Pattern | Rows | Steps | Peak above background | Luminance sum | Counted between neighbouring frames |
| --- | --- | --- | ---: | ---: | --- |
| `y033` | 2..3 | +20.10, +20.82, −40.92 | 40.92 | 61.02 | rise and fall |
| `y033` | 12..13 | +38.69, −19.55, −19.14 | 38.69 | 57.83 | rise only |
| `y033` | 22..24 | +20.10, +20.82, −20.82, −20.10 | 40.92 | 81.12 | rise and fall |
| `y033` | 31..32 | +20.10, +20.82, −40.92 | 40.92 | 61.02 | rise and fall |
| `y036` | 12..13 | +38.20, −18.57, −19.62 | 38.20 | 57.82 | rise only |
| `y038` | 12..13 | +38.22, −19.76, −18.47 | 38.22 | 56.69 | rise only |
| `l034` | 2..3 | +19.55, +19.96, −39.51 | 39.51 | 59.06 | fall only |
| `l034` | 12..13 | +39.51, −19.96, −19.55 | 39.51 | 59.06 | rise only |
| `l034` | 22..24 | +19.55, +19.96, −19.96, −19.55 | 39.51 | 78.61 | neither |
| `l034` | 31..32 | +19.55, +19.96, −39.51 | 39.51 | 59.06 | fall only |

The other excursions of `y036` and `y038` have the shape of their `y033` counterparts, with
luminance sums of 62.18 and 83.19, and 61.71 and 81.77.

In the `y` patterns the disputed excursion holds 92 to 95% of the luminance sum of the excursion
before it, which the lists count as a flash. In `l034` the four excursions have the same peak.
Three have the same luminance sum, each with one change counted between neighbouring frames, and
the largest has none counted. The reading of neighbouring frames separates these excursions by
the size of single steps. In `y033` a change of 40.92 cd/m2 over two frames counts with steps of
20.10 and 20.82, and one of 38.69 over two frames does not count with steps of 19.55 and 19.14.

How a flash acts is described by its rate, its strength and its area. The rate here is about
3 flashes per second. For a waveform that repeats at 3 Hz, a change made in two equal steps one
frame apart in place of one step lowers the size of the 3 Hz part by the factor
cos(π · 3 / 30) = 0.951, which is 5%. No source found measures people with photosensitive epilepsy
on changes that take one frame against changes that take two, and the 2024 paper says that no
such data exists. So the numbers above speak against leaving out a change because it took two
frames. They do not show where an upper bound belongs.

## The nine frames of Ofcom

| Finding | Source | Mark |
| --- | --- | --- |
| "successive flashes for which the leading edges are separated by nine frames or more are acceptable in a 50 Hz environment, or separated by ten frames or more are acceptable in a 60 Hz environment" | [ITU-R BT.1702-0](https://www.itu.int/dms_pubrec/itu-r/rec/bt/R-REC-BT.1702-0-200502-I!!PDF-E.pdf), 02/2005, Appendix 1 | VERIFIED |
| The current ITU-R text gives the same allowance as 360 ms and 334 ms | ITU-R BT.1702-3, Annex 1, Guideline 1 | VERIFIED |
| Ofcom's text describes European television, with each picture "refreshed 50 times each second" | Ofcom Annex 1, paragraph 2 | VERIFIED |
| The Trace author reads the allowance of both texts as a time: flashes "with leading edges >334 ms apart" | Jordan 2025, section 3.2 | VERIFIED |
| Of the 12 videos that the lists of `broadcast_30fps_01` and `broadcast_30fps_combo01` fail for luminance flashes, 8 have every leading-edge gap at 9 frames or more: `f002f038`, `f003f014`, `f004f013`, `f005f021`, `f008fr016`, `f005_002fb`, `f006_001fl` and `f008_002fl` | counted between neighbouring frames from the source CSVs | VERIFIED |

A nine-frame allowance counted in frames of a 30 fps video would pass those eight, which the
lists fail under Ofcom. So the lists do not apply it, and it does not explain the listed passes.

Under the applied reading the rising runs of `f001y033`, `f005y036` and the `y038` target start
at frames 11, 21, 31 and 40, with gaps of 10, 10 and 9 frames. Those of `f006l034` start at
frames 12, 21, 32 and 41, with gaps of 9, 11 and 9 frames. Each video has a gap of 9 frames,
300 ms, and four leading edges within 29 frames. That is below 360 ms, the 50 Hz number, and
below 334 ms, the 60 Hz number, so the two readings of the allowance as a time give the same
result here. seizurecheck keeps the 360 ms of
[ADR 0157](../adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md).

## The red sequences

All four red cases hold two saturated reds in successive frames next to a colour that is not red.
Distances are on the CIE 1976 u'v' diagram, from the sRGB colours of the CSV rows.

| Pattern | Rows | Colours | Colour to the red next to it | Colour to the other red |
| --- | --- | --- | ---: | ---: |
| `001p` | 5..7 | (149, 34, 68), (139, 50, 50), (60, 132, 132) | 0.195 | 0.217 |
| `001p` | 7..9 | (60, 132, 132), (139, 50, 50), (158, 5, 81) | 0.195 | 0.237 |
| `001fl` | 29..31 | (158, 5, 81), (149, 34, 68), (129, 107, 193) | 0.194 | 0.201 |
| `001fl` | 31..33 | (129, 107, 193), (139, 50, 50), (158, 5, 81) | 0.193 | 0.201 |
| `002fl` | 10..12 | (158, 5, 81), (139, 50, 50), (60, 132, 132) | 0.195 | 0.237 |
| `002fl` | 12..14 | (60, 132, 132), (139, 50, 50), (149, 34, 68) | 0.195 | 0.217 |

So each change to or from red stays under 0.2 between neighbouring frames and exceeds it across
two frames. The linear red share of each red is 0.802 or 0.803, above the 0.8 of the definition.
The smallest margin is that of `001fl`: 0.2014 against 0.2.

The evidence for red is thinner than for luminance. ITU-R and Ofcom define neither the saturated
red nor a distance. seizurecheck takes both from ISO, so without the borrowed definition these two
rule sets have no red check, and the listed passes come from the borrowed distance of 0.2 held
against each step. Clause 5.2.3 of the ISO draft leaves the sampling open, as the published text does, and no source found
says whether a change of colour through a second red acts like one step. ADR 0287 decides the
twelve red comparisons on martinfrancois's priority.

## Event witnesses under both readings

Frames are zero-based video frames, as in the timing evidence: CSV row r is frame r + 9. A peak
is the largest number of run starts in a half-open second. These are calculations from the source
rows, made apart from seizurecheck.

| Set/video | Kind | Listed | Neighbouring frames: peak and run starts | Applied reading: peak and witness | Measured first failing frame |
| --- | --- | --- | --- | --- | ---: |
| `broadcast_30fps_01/f001y033` | luminance | pass | 5: 11, 13, 21, 33, 40 | 7: 11, 13, 21, 23, 31, 33, 40 | 40 |
| `broadcast_30fps_01/f005y036` | luminance | pass | 5: 11, 13, 21, 33, 40 | 7: 11, 13, 21, 23, 31, 33, 40 | 40 |
| `broadcast_30fps_01/f006l034` | luminance | pass | 3: 13, 21, 42 | 7: 12, 13, 21, 23, 32, 34, 41 | 41 |
| `broadcast_30fps_inf01/f003y038_f005cs035` | luminance | pass | 5: 11, 13, 21, 34, 40 | 7: 11, 13, 21, 23, 31, 34, 40 | 40 |
| `broadcast_30fps_combo01/f001_001p` | red | pass | 5: 11, 12, 21, 22, 40 | 7: 11, 12, 16, 18, 21, 22, 40 | 36 |
| `broadcast_30fps_combo01/f007_001p` | red | pass | 5: 11, 12, 21, 22, 40 | 7: 11, 12, 16, 18, 21, 22, 40 | 36 |
| `broadcast_30fps_combo01/f006_001fl` | red | luminance only | 6: 16, 17, 26, 27, 36, 37 | 8: 16, 17, 26, 27, 36, 37, 40, 42 | 34 |
| `broadcast_30fps_combo01/f008_002fl` | red | luminance only | 5: 11, 12, 31, 32, 40 | 7: 11, 12, 21, 23, 31, 32, 40 | 40 |

Each target mask holds 522,240 pixels, above the 518,400 that are a quarter of the frame. In the
`y038` video, frame 33 shows 166.2 cd/m2 after 187.7, a darker image above 160 cd/m2, so the fall
counts one frame later. The luminance flashes of the two `fl` videos reach seven run starts under
both readings, as their lists say. A failure reports seven transitions as soon as the limit of six
is passed, so the measured count of `f006_001fl` is 7 where the witness holds 8. Since
[ADR 0325](../adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md)
the red failures of `f001_001p`, `f007_001p` and `f006_001fl` start at frames 36, 36 and 34,
where the red share turns; the applied reading of this table is the sampled one.

## What a report says

The release candidate of `7e181e9b` was run on 2026-11-29 on the eight videos, written as FFV1
files by the Trace generator, under the three rule sets. All 24 results fail. Per failure:

| Failure | What the summary, the JSON report and the HTML report say |
| --- | --- |
| Every failure | `transition-within-66-ms` is among the interpretations whose lenient reading seizurecheck does not evaluate, "so the failure can still rest on one of them". Every flash failure of any video carries this |
| Luminance flashes under Ofcom | "This failure rests on one interpretation alone", `nine-frames-are-360-ms`, and the video would pass Ofcom under the lenient readings seizurecheck evaluates |
| Red flashes under ITU-R and Ofcom | The failure rests on `red-flash-by-the-iso-definition`. That of `f008_002fl` under Ofcom rests on `nine-frames-are-360-ms` too, each alone |
| Luminance flashes of the two `fl` videos | As listed, and under Ofcom they rest on `nine-frames-are-360-ms` alone too |
| Red flashes under ISO, luminance flashes under ITU-R and ISO | The failure remains under every lenient reading seizurecheck evaluates |

Since [ADR 0449](../adr/0449-the-leading-edge-allowance-is-read-leniently-in-either-direction.md)
the 9 frames of the video accept a pixel only when its rises and its falls are both 9 frames apart.
In `f006l034` and the `y038` video the falls at frames 34 and 42 are 8 frames apart, and only the
rises are 9 or more. The failure of `f006l034`, frames 41 and 42, and the second one of the `y038`
video, frame 42, then rest on no reading of Ofcom alone. The 9 frames and the allowance in either
direction (`ofcom-pacing-follows-from-the-count`) remove them together, so both videos would still
pass Ofcom under the lenient readings. The first failure of the `y038` video, frame 40, still rests
on the 9 frames alone.

The report names the reading and does not claim that the failure would go without it, because
seizurecheck does not run the reading of neighbouring frames.
[Issue 94](https://github.com/martinfrancois/seizurecheck/issues/94) holds that second run. Under
ADR 0256 a disclosure does not resolve a disagreement. The sections above do that work.

## What would change the decision

Two facts could reopen ADR 0287. Neither can be had from published sources.

* A statement by the ITU-R, Ofcom or ISO that their text compares neighbouring frames only. The
  question: "At 30 frames per second a quarter of the screen shows 68.4, 87.9, 107.9, 87.9 and
  68.4 cd/m2 in five successive frames. Is that a flash under your text, although no two
  successive frames differ by 20 cd/m2? If it is not, which provision limits the comparison to
  successive frames?"
* The result of a current Harding FPA run on the six videos listed as passing. That would show
  how a broadcast analyser of today reads the standards. It is practice and not the text.

For red under ISO a third fact would help: a statement by ISO on whether a change that reaches a
colour more than 0.2 from a saturated red through a second saturated red, over two frames at
30 fps, is the change of clause 5.2.3.

A question for the Trace authors would settle the origin of the lists and not the meaning of a
broadcast standard: "Do the expected results of the `l` and `y` patterns apply your 66 ms
proposal, or do they hold each step between neighbouring frames against the threshold? Section
6.4.1 of your 2024 paper says that a transition at 30 fps may take one or two frames."

## Regression protection

`the_eight_broadcast_trace_dispositions_keep_the_listed_results_beside_the_measured_failures` in
`crates/seizurecheck-core/tests/flash/trace.rs` keeps each listed result, the measured failure with
its kind, first frame and seven transitions under the three rule sets, the interpretations each
failure rests on, and the reading it names. It finds no failure of another kind in the four
luminance videos.
`the_eight_broadcast_trace_dispositions_agree_with_their_lists_without_one_two_frame_change`
changes the source rows of each video in memory. Since
[ADR 0325](../adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md)
the three rule sets count transitions between turning points, so a control has to change what
the turning points see:

| Video | Rows, one-based | Original colour | Control colour | Effect |
| --- | --- | --- | --- | --- |
| `f001y033` | 12 | (177, 177, 177) | (158, 158, 158) | the peak of the disputed excursion takes the level of the frame after it |
| `f005y036` | 12 | (222, 222, 222) | (209, 209, 209) | the same |
| `f006l034` | 12 | (194, 194, 194) | (177, 177, 177) | the same |
| `f003y038_f005cs035`, `y038` layer | 12 | (246, 246, 246) | (234, 234, 234) | the same |
| `f001_001p`, `f007_001p`, `f006_001fl`, `f008_002fl` | every saturated red | (158, 5, 81) and (149, 34, 68) | (139, 50, 50) | each other colour stays more than 0.2 from the reds on both sides of it, or less than 0.2 from both |

No control creates a change of the critical difference between neighbouring frames. The red
controls go further than one row because the turning point of the red share lies on the red of
highest share, and the three reds differ in share by 0.001 at most: a single changed row leaves
an earlier red of the same colour as the turning point. With the control, the test finds no flash
failure in the six videos under the three rule sets, and in the two `fl` videos the luminance
flash failure at frame 40 alone, as listed. Until ADR 0325 each control changed one row: a
luminance control held the first step of the fall at row 14 for one more frame, and a red control
gave one red the colour of the next.

The earlier luminance controls rested on the 66 ms alone, because they slowed a fall to 67 ms,
which a count between turning points still finds. So the controls changed with ADR 0325 and the
dispositions stayed. The original definitions and CSVs are not changed.
