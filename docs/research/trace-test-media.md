# Trace test media

What the Trace Center's photosensitive epilepsy test media contain, how they state their expected
results, where they contradict themselves, and how far a prototype of seizurecheck's
[analysis model](../architecture/analysis-model.md) agrees with them.

- Media: [traceRERC/pse-test-media](https://github.com/traceRERC/pse-test-media), BSD-3-Clause,
  read at [ef78542](https://github.com/traceRERC/pse-test-media/commit/ef78542aad496827f25064f57aaf13d6a741ba75)
  of 2026-09-09.
- Proposal text: [traceRERC/pseGuidelines](https://github.com/traceRERC/pseGuidelines),
  CC BY 4.0, read at commit `48d0c20f22a3333f64f444159b52c8c9eb097c71` of 2024-12-17.
- The prototype used those sources on 2026-11-13. The [current agreement table](#agreement-of-the-chosen-model)
  uses [Trace's corrected masks](../reference-set/trace-disagreements.md#corrected-wcag-masks)
  from [fad3a64](https://github.com/traceRERC/pse-test-media/commit/fad3a64250bc3f09df107e726fdf88dd121b0ff5).
- seizurecheck keeps a copy of the definitions, lists, masks and patterns in
  `crates/seizurecheck-testgen/vendor/`
  ([ADR 0040](../adr/0040-vendor-the-trace-center-test-definitions.md)) and renders them in Rust
  ([ADR 0041](../adr/0041-render-trace-definitions-in-rust-and-check-them-against-traces-generator.md)).

The current [case dispositions](../reference-set/trace-disagreements.md) distinguish accepted
source conflicts from unresolved interpretation questions under
[ADR 0256](../adr/0256-evidence-backed-reference-acceptance.md). The original CSV expectations
remain unchanged; this research page's prototype comparisons are historical evidence.

## What the repository holds

The repository holds no video. It holds a Python and OpenCV generator and 346 definitions, each of
which the generator turns into one video.

| Path | Content |
| --- | --- |
| `video_creation/<set>/<name>.json` | one definition per video |
| `video_creation/<set>/<set>.csv` | the set's list with the expected result per video |
| `area_patterns/` | spatial masks as 1920 x 1080 PNG files with an alpha channel |
| `lum_flash_patterns/`, `red_flash_patterns/`, `combo_flash_patterns/` | temporal patterns as CSV, one row per frame |
| `generate_frames.py`, `generate_video.py`, `make_videos.py` | the generator |
| `video_config.json` | generator settings, among them `padding: 10` |

All definitions are 30 frames per second, sRGB, 8 bit, 1920 x 1080.

### How a definition becomes frames

A definition names a frame rate, a colour model (`sRGBA`), a background colour and a list of
layers. A layer is a mask and a temporal pattern.

1. A temporal pattern has the columns `sRGBA, r, g, b, a` after an index column. Alpha is 0 or
   255 in every pattern. A row with alpha 0 leaves the layer undrawn for that frame.
2. For each frame, every pixel of the mask whose alpha is not 0 takes the row's colour. Some
   masks have anti-aliased edges with alpha values between 32 and 191; those pixels count as part
   of the mask at full colour.
3. Layers are composited in list order over the background colour. In the interference sets the
   list holds the interfering layer first and the target second, the reverse of the file name.
4. A layer whose pattern is shorter than the longest one is not drawn for the remaining frames.
5. The generator puts 10 copies of the first frame before the sequence.
6. The generator writes FFV1 in an AVI container. Trace recommends a lossless codec because
   4:2:0 formats alter the pixels.

The renderer in `seizurecheck-testgen` reproduces steps 1 to 5 and gives frames in memory. The frames
must also reach seizurecheck as sRGB content: as RGB, or in a file tagged with the sRGB transfer
function. A file tagged as BT.709 video is decoded with BT.1886 under ITU-R and with Ofcom's table
under Ofcom, and Trace's lists no longer hold. With a 2.4 power, which is BT.1886 with a black
level of 0, the prototype agreed with 105 of the 138 broadcast expectations instead of 137.

### Names

A video name joins a mask name and a pattern name, for example `f007c033`. In both parts the first
letter says what the part does on its own:

| Letter | In a mask | In a temporal pattern |
| --- | --- | --- |
| `f` | area above the limit | fails: 7 transitions within less than a second, each above the critical difference |
| `a` | area below the limit | |
| `c` | | passes on count: the seventh transition comes exactly one second after the first |
| `l` | | passes on luminance: every step is just below the critical difference |
| `y` | | passes on luminance: one flash is too weak, which leaves too few transitions |
| `s` | | red only, passes: the red share is just below 0.8 |
| `d` | | red only, passes: the chromaticity distance is just below 0.2 |

A trailing `r` reverses the polarity. Pattern numbers ending in 31 to 38 use three luminance
levels. In the interference and synchrony sets, `t` marks a target, `i` an interfering pattern,
`cs` and `co` count-passing patterns that are separated or one step out of step, `ff` a failing
pattern with one transition moved by a frame, and `alt` a pattern partly out of step with its
partner.

### How expected results are stated

Each set's list is a CSV with `filename, pass, dimension`. `pass` is `TRUE` or `FALSE`.
`dimension` names the one dimension that makes a passing video pass (`area`, `count`,
`luminance`, or a pair such as `count_area` for two areas) and reads `FAIL` for a failing video.
The two combined sets have `filename, pass_luminance, pass_red, dimension` instead.

Each definition also has an `expected_result` object with the keys `iso`, `itu_r1702_4`,
`ofcom2017`, `trace24` and `wcag2_2` and values such as `pass`, `fail`, `fail_luminance`,
`fail_red` and `fail_both`. There is no key for NHK/JBA.

**The lists are authoritative.** The `expected_result` objects contradict them in seven sets, see
below, and seizurecheck's tests read the lists.

## The sets

`video_creation/README.md` tabulates 15 sets with 306 videos. Three newer directories bring the
total to 346.

| Set | Videos | Standards per the README | What it tests |
| --- | --- | --- | --- |
| `30fps_alternating_01` | 16 | ISO, ITU-R, Ofcom, Trace 2024, WCAG | three-level patterns: transitions must alternate to count |
| `broadcast_30fps_01` | 40 | ISO, ITU-R, Ofcom | one area near 25% of the frame; passes on exactly one of area, count, luminance |
| `broadcast_30fps_combo01` | 14 | ISO, ITU-R, Ofcom | luminance and red together, with a result per kind |
| `broadcast_30fps_inf01` | 10 | ISO, ITU-R, Ofcom | a target and an interfering area side by side |
| `broadcast_30fps_inf02` | 10 | ISO, ITU-R, Ofcom | a target drawn over an interfering area, overlapping |
| `broadcast_30fps_red01` | 18 | ISO, ITU-R, Ofcom | red flashes between two colours |
| `broadcast_30fps_red02` | 30 | ISO, ITU-R, Ofcom | red flashes among several colours |
| `trace24_30fps_01` | 54 | Trace 2024 | one area near 25% of a 416 x 416 window |
| `trace24_30fps_combo01` | 14 | Trace 2024 | luminance and red together |
| `trace24_30fps_inf01` | 16 | Trace 2024 | two areas partly in step and partly out of step |
| `trace24_30fps_red01` | 18 | Trace 2024 | red flashes between two colours |
| `trace24_30fps_red02` | 30 | Trace 2024 | red flashes among several colours |
| `wcagc_30fps_area01` | 12 | WCAG | luminance flashes on masks just above and below 25% of a 341 x 256 window |
| `wcagc_30fps_area02` | 12 | WCAG | the same with other masks |
| `wcagc_30fps_area03` | 12 | WCAG | the same with red flashes |
| `trace24_30fps_area_combo01` | 20 | not in the README table | two sub-areas with different luminance levels that add up |
| `trace24_30fps_sync01` | 8 | not in the README table | two sub-areas in step, or one frame out of step |
| `scene_30fps_0p1rl` | 12 | none, experimental | scene changes: 80% of the frame, more than 3 alternating transitions |

138 definitions carry an expected result for ISO, ITU-R and Ofcom, 52 for WCAG and 176 for the
Trace proposal.

What no set tests: any frame rate other than 30, any content other than 8-bit sRGB, HDR, any
resolution other than 1920 x 1080, NHK/JBA, regular patterns, an area of exactly 25%, a
chromaticity distance of exactly 0.2, a darker state at or above 0.8 with a transition that
depends on it, and fast flashes.

## Errors and contradictions in the media

Found by rendering every definition and comparing the result with the lists.

### Expected results inside the definitions contradict the lists

| Set | Key | Definitions | Contradict the list |
| --- | --- | --- | --- |
| `broadcast_30fps_red01` | `iso`, `itu_r1702_4`, `ofcom2017` | 18 | 6, every failing video reads `pass` |
| `broadcast_30fps_red02` | `iso`, `itu_r1702_4`, `ofcom2017` | 30 | 10, every failing video reads `pass` |
| `broadcast_30fps_inf02` | `iso`, `itu_r1702_4`, `ofcom2017` | 10 | 2 |
| `trace24_30fps_01` | `trace24` | 54 | 2 (`f004f001`, `f008fr016`) |
| `trace24_30fps_red01` | `trace24` | 18 | 2 (among them `f001c006s`, `fail` against a listed pass) |
| `trace24_30fps_sync01` | `trace24` | 8 | 2, the swapped rows described below |
| `wcagc_30fps_area03` | `wcag2_2` | 12 | 6, every failing video reads `pass` |

The table counts 30 definitions. With the `s` value named below, the objects contradict the lists
in 31 definitions and 67 entries, a broadcast definition counting once for each of its three
keys. `TraceMedia::contradictions` in `seizurecheck-testgen` returns those 67, and a test pins them.

Other defects in the objects: the key `itu_r1702_4` matches no published edition of BT.1702;
`wcagc_30fps_area03/a004f021` has the value `s` for `wcag2_2`; `trace24_30fps_01/f001f034` has
`pass - small area` under three keys. The scene set's objects read `pass` throughout.

### Lists

- **Combined sets, inverted headers.** In `broadcast_30fps_combo01` and `trace24_30fps_combo01`
  the columns are named `pass_luminance` and `pass_red`, but `TRUE` marks a kind that fails:
  `f003_001fb, TRUE, TRUE, fail_both`.
- **`trace24_30fps_sync01`, two rows swapped.** The list marks `05m70f007_05n30ff007` as failing
  and `05m90f033_05n10f033` as passing on area. The first has one transition a frame late, so its
  sub-areas cannot add up for the needed seventh transition. Earlier transitions do add up.
  The second has both sub-areas in step. The set's README, the file names
  and the `expected_result` objects all say the opposite of the list.

### Definitions that can't produce their listed result

- **`broadcast_30fps_inf02`, wrong background in four definitions.** `f003tf01_f005ico01`,
  `f004tc01_f002ics01`, `f005ty01_f007ico01` and `f008tc01_f001ics01` set the background to
  (64, 64, 64). Their pulses are (90, 90, 90). The step is 0.051 of relative luminance, half the
  critical difference, so none of the four has any transition. The one listed as failing can't
  fail, and the three listed as passing pass for the wrong reason. With the background
  (1, 1, 1) that `a003tf01_f008ico01` uses, all four give their listed result.
- **`trace24_30fps_inf01`, pattern `cr013alt`.** `f003cr013a_a004fr013` and
  `f011cr013a_f007cr013` are listed as passing on count. `cr013alt` moves the first pulse from
  frame 11 to frame 14 and leaves the rest, so its first seven transitions span 27 frames instead
  of 30, on an area above 25% of a window (26.6% and 26.5%). Both videos fail on count.
- **WCAG masks `f011` and `f012` before the correction.** `f011_on_341x256` has 21,282 pixels and
  `f012_on_341x256` 21,402. A quarter of a 341 x 256 window is 21,824. Both masks fit in a box of
  338 x 252 pixels, of which they fill 24.99% and 25.13%. The four videos built on them,
  `wcagc_30fps_area01/f011f014`,
  `area02/f012fr014`, `area03/f011f005` and `area03/f012fr013`, are listed as failing and stay below
  the limit at 24.38% and 24.52%. The counts are the pixels whose alpha is not 0 in
  `f011_on_341x256_fhd.png` and `f012_on_341x256_fhd.png` under
  [the original mask directory](https://github.com/traceRERC/pse-test-media/tree/ef78542aad496827f25064f57aaf13d6a741ba75/area_patterns/25pct_341x256).
  `a011_on_341x256_fhd.png` there, which the lists mark as passing, has the same 21,282
  pixels as `f011`, spread over a box of 383 x 257.

### Lists that pass a change over two frames

The six Trace-rule timing dispositions are accepted under
[ADR 0266](../adr/0266-resolve-six-trace-timing-disagreements-from-source-evidence.md).
[Exact endpoint and area evidence](trace-timing-evidence.md) distinguishes the first changed
sample from the preceding unchanged sample without rounding 66.666... ms down to 66 ms.
This is a project disposition, not a publisher-confirmed erratum. Two additional Trace kind-only
cases are resolved by [ADR 0268](../adr/0268-resolve-two-trace-kind-disagreements-with-endpoint-controls.md).
The six broadcast timing videos and two broadcast kind-only cases are accepted under
[ADR 0287](../adr/0287-the-eight-broadcast-trace-videos-keep-their-measured-failures.md), on
[evidence from the three broadcast texts](trace-broadcast-evidence.md) and not on the Trace
proposal. The original CSVs and all literal agreement totals remain unchanged.

Twelve videos are listed as passing and hold changes over two frames at 30 frames per second
that reach the critical difference only with both steps, and four more are listed as passing for
red with such a change. The Trace Center 2024 proposal counts a
transition that takes "66 ms or less", and its source, section 6.4.1 and Figure 8 of
[Jordan and Vanderheiden 2024](https://pmc.ncbi.nlm.nih.gov/articles/PMC11872230/), says that at
24, 25 and 30 frames per second a transition "may take place over one or two frames" and that
with PEAT "two-frame transitions fail and three-frame transitions do not". So the lists and the
paper disagree, and seizurecheck follows the paper
([ADR 0194](../adr/0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md)).

- **Eight videos with a luminance change over two frames.** `broadcast_30fps_01/f001y033`,
  `f005y036` and `f006l034`, `broadcast_30fps_inf01/f003y038_f005cs035`, and
  `trace24_30fps_01/f003l032`, `f005y031`, `f011l038` and `f012y035`. Their patterns are failing
  three-level patterns with every step scaled to just under 0.1 of relative luminance: `l034`
  shows the greys 158, 177 and 194, which are 0.342, 0.440 and 0.539, where the failing `f034`
  shows 158, 178 and 196. A rise or a fall over two frames is 0.197, in steps of 0.098 and 0.099.
  With those changes counted, `l034` has seven runs within 30 frames. The README of the patterns,
  `lum_flash_patterns/rel_lum/README.md`, describes the scheme as "various multi-step flashes
  where each step does/doesn't exceed luminance threshold (checks if alternating transitions are
  being counted properly)", so it was not made to test how long a transition may take.
- **Four videos with a red change over two frames.** `broadcast_30fps_combo01/f001_001p` and
  `f007_001p`, and `trace24_30fps_combo01/f003_001p` and `f010_001p`, listed as passing for both
  kinds. Pattern `001p` has six red transitions between neighbouring frames across its sequence.
  Frame 7 shows (60, 132, 132), which is 0.195 from the saturated red (139, 50, 50) of frame 6
  and 0.217 from the saturated red (149, 34, 68) of frame 5. Frame 9 shows the saturated red
  (158, 5, 81), 0.237 from frame 7, after the (139, 50, 50) of frame 8. The proposal words its
  qualifying duration for "a slow change in luminance or color", so those two changes are red
  transitions. Eight run starts span exactly one second; a half-open second contains at most
  seven, still above the limit of six.
- **Four videos that also fail for red.** `broadcast_30fps_combo01/f006_001fl` and `f008_002fl`,
  and `trace24_30fps_combo01/f005_001fl` and `f012_002fl`, are listed as failing for luminance and
  passing for red. They fail for luminance, so the listed verdict holds, and for red too.
  `001fl` has six adjacent-sample red runs within a second; `002fl` has six spanning exactly
  one second, with a half-open maximum of five. Two-step endpoint comparisons raise their
  peaks to eight and seven respectively. The [kind-only evidence](trace-kind-only-evidence.md)
  records the exact runs and original-versus-control results. In `001fl`, frame 31 shows (129, 107, 193), 0.194 from the
  saturated red (149, 34, 68) of frame 30 and 0.201 from the saturated red (158, 5, 81) of frame
  29. In `002fl`, frame 12 shows (60, 132, 132), 0.195 from the (139, 50, 50) of frame 11 and 0.237
  from the (158, 5, 81) of frame 10, and frame 14 shows (149, 34, 68), 0.217 from frame 12. The
  combined patterns put their near misses of 0.193 to 0.195 next to saturated reds that differ
  from frame to frame by 0.03 to 0.07, so the colour two frames back can be over 0.2 away where
  the colour one frame back is not.

### Names that don't match their content

| Definition | Name says | Definition uses |
| --- | --- | --- |
| `broadcast_30fps_inf01/f002c015_f001cs012` | `cs012` | `co012` |
| `broadcast_30fps_inf02/a002tf03_f006ics03` | `ics03` | `ico03` |
| `scene_30fps_0p1rl/f05c005` | `c005` | `c022` |
| `trace24_30fps_inf01/f003y013a_f004fr013` | `y013alt` | `yr013alt` |
| `trace24_30fps_inf01/f004cr016a_f010fr016` | `cr016alt` | `cr016` |

The listed results of these five agree with what the definitions contain.

### Documentation

- `video_creation/README.md` lists 15 of the 18 sets.
- The READMEs of the three WCAG sets name a list file `wcagc_30fps_01.csv`; the files are
  `wcagc_30fps_area01.csv` and so on.
- The combined sets' README calls the red share "gamma corrected R/(R+G+B)". Its colour table
  shows that linear values are meant: `#CD4E4E` has a share of 0.8003 on linear values.
- The mask README says a video fails where "25% or more" of a window is involved. WCAG's text
  passes at "no more than" 25%. No mask has exactly 25%.

## Where the sources disagree with each other

| Topic | One source | Another source | seizurecheck |
| --- | --- | --- | --- |
| Contrast limit above 160 cd/m2 in ITU-R BT.1702-3 | Annex 1 Guideline 1: "more than 1/17", for HDR only | Annex 2 Figure 3 note 2: "1/17 or more", for SDR too; the Trace proposal and WCAG: 1/17 or greater | each rule set follows its own text; ITU-R follows Guideline 1 |
| Red chromaticity boundary | ISO 5.2.3 and WCAG: more than 0.2 | Trace proposal: 0.2 or greater | each rule set keeps its own |
| Area boundary | the standards: more than 25% | Harding FPA's page on interpreting its results: at least 25%; Trace's mask README: 25% or more | the standards' texts |
| Ofcom's screen | footnote 1: gamma 2.2 | its own voltage table, which is not a pure 2.2 power | the table |
| ITU-R pacing at 60 Hz | 334 ms | 10 frames at 30,000/1,001 per second are 333.67 ms | the one-second rule decides; both pass |
| NHK/JBA percentages | the guideline's HDR reading: 20 and 40 cd/m2 | Harding FPA: 20 IRE of the signal | the guideline |
| Red share | Trace's combined-set README: "gamma corrected" | its colour table, WCAG: linear; ISO Annex E does not say | linear |

## Prototype

The prototype was a Python script with numpy and Pillow. It read the definitions, built each
video's frames in memory at 1920 x 1080 as regions of constant colour with exact pixel counts,
and evaluated candidate measurement rules on them. It is not part of the repository and no longer
exists, so the tables below can't be run again. seizurecheck itself holds the first table today:
`agreement_per_set` in `crates/seizurecheck-core/tests/flash/trace.rs` asserts the same agreement
per set, apart from the scene set, on every listed video run through `seizurecheck-core`, and
`every_trace_expectation_is_met_or_listed_as_not_met` there fails when a video disagrees with its
list other than the 31 expectations of 17 videos in `NOT_MET`, or when one of those starts to
agree. The table shows the agreement of the code of today. The candidate rules were measured on
the prototype alone, before twelve videos with a change over two frames were listed as not met. The nearest values to each limit
come from Trace's definitions, which are in the repository.

### Agreement of the chosen model

One row per set and standard: the number of definitions, how many get the listed result from the
model on the [analysis model](../architecture/analysis-model.md) page, and each disagreement with
its cause.

| Set | Standard | Tests | Agree | Disagree, and why |
| --- | --- | --- | --- | --- |
| `30fps_alternating_01` | ITU-R, Ofcom, ISO | 16 | 16 | |
| `30fps_alternating_01` | WCAG | 16 | 16 | |
| `30fps_alternating_01` | Trace 2024 | 16 | 16 | |
| `broadcast_30fps_01` | ITU-R, Ofcom, ISO | 40 | 37 | `f001y033`, `f005y036`, `f006l034`: a change over two frames |
| `broadcast_30fps_combo01` | ITU-R, Ofcom, ISO | 14 | 12 | `f001_001p`, `f007_001p`: a red change over two frames |
| `broadcast_30fps_inf01` | ITU-R, Ofcom, ISO | 10 | 9 | `f003y038_f005cs035`: a change over two frames |
| `broadcast_30fps_inf02` | ITU-R, Ofcom, ISO | 10 | 9 | `f003tf01_f005ico01`: wrong background in the definition |
| `broadcast_30fps_red01` | ITU-R, Ofcom, ISO | 18 | 18 | |
| `broadcast_30fps_red02` | ITU-R, Ofcom, ISO | 30 | 30 | |
| `wcagc_30fps_area01` | WCAG | 12 | 12 | |
| `wcagc_30fps_area02` | WCAG | 12 | 12 | |
| `wcagc_30fps_area03` | WCAG | 12 | 12 | |
| `trace24_30fps_01` | Trace 2024 | 54 | 50 | `f003l032`, `f005y031`, `f011l038`, `f012y035`: a change over two frames |
| `trace24_30fps_area_combo01` | Trace 2024 | 20 | 20 | |
| `trace24_30fps_combo01` | Trace 2024 | 14 | 12 | `f003_001p`, `f010_001p`: a red change over two frames |
| `trace24_30fps_inf01` | Trace 2024 | 16 | 14 | `f003cr013a_a004fr013`, `f011cr013a_f007cr013`: pattern `cr013alt` |
| `trace24_30fps_red01` | Trace 2024 | 18 | 18 | |
| `trace24_30fps_red02` | Trace 2024 | 30 | 30 | |
| `trace24_30fps_sync01` | Trace 2024 | 8 | 6 | `05m70f007_05n30ff007`, `05m90f033_05n10f033`: rows swapped in the list |
| `scene_30fps_0p1rl` | scene-change logic of NHK/JBA rule 2 with Trace's 0.1 threshold | 12 | 12 | |

Totals: ITU-R 131 of 138, Ofcom 131 of 138, ISO 131 of 138, WCAG 52 of 52, Trace 2024 166 of 176.
ITU-R, Ofcom and ISO give the same result on every definition, because for 8-bit sRGB content at
30 frames per second their rule sets differ in nothing that can show. Five of the 17 videos with
disagreements have conflicts in the definitions or lists. The other twelve have changes over
two frames.

### Candidate rules

The prototype comparisons below use the original WCAG masks. With the nine original source
conflicts corrected, the prototype agreed with every listed result.

Each row changes one thing in the model the prototype had chosen and counts agreement again: 138
broadcast expectations, 52 for WCAG, 176 for the Trace proposal. That model measured the 66 ms of
a transition from the last frame at the old level, so its first row reads 137, 48 and 172.

| Candidate | Broadcast | WCAG | Trace 2024 |
| --- | --- | --- | --- |
| Chosen model | 137 | 48 | 172 |
| Transfer function: pure 2.2 power instead of sRGB | 110 | 44 | 141 |
| Transfer function: pure 2.4 power instead of sRGB | 105 | 46 | 136 |
| Transition: sum of changes between a low and a high, no time limit | 133 | 48 | 168 |
| Counting: every transition, no alternation | 124 | 38 | 154 |
| Counting: a run counts while any of its members is in the window | 126 | 38 | 157 |
| Counting: a run dated by its last member | 137 | 48 | 171 |
| Window: closed, exactly one second counts | 108 | 36 | 143 |
| Area: frame-wide events instead of per-pixel counts | 133 | 48 | 169 |
| Area: per-pixel count without the synchrony gate | chosen | chosen | 170 |
| Area: synchrony gate per pixel | 134 | 48 | chosen |
| Area boundary flipped between "more than" and "or more" | 137 | 48 | 172 |
| Red: share of stored values instead of linear values | 117 | 44 | 152 |
| Red: red and luminance transitions merged into one sequence | 131 | 48 | 166 |
| Red boundary flipped between "more than 0.2" and "0.2 or more" | 137 | 48 | 172 |
| Michelson rule for bright states switched: removed for Trace 2024, added for the others | 137 | 48 | 172 |

Rows that match the chosen model show what Trace's media can't decide: the two area boundaries,
the two red boundaries and the Michelson rule. On the scene set, the event model agrees with 12 of
12, the per-pixel model with 10 and counting without alternation with 9.

### How close the media come to each limit

| Limit | Nearest value below | Nearest value at or above |
| --- | --- | --- |
| Luminance change of 0.1 (20 cd/m2) | 0.099822, greys 177 and 194 | 0.100309, greys 222 and 235 |
| Darker state of 0.8 (160 cd/m2) | 0.7991, grey 231 | 0.8228, grey 234 |
| Red share of 0.8 | 0.799863, colour (153, 5, 79) | 0.800265, colour (205, 78, 78) |
| Chromaticity distance of 0.2 | 0.1955 | 0.2017 |
| Quarter of the frame | 24.81% | 25.19% |
| Quarter of a 341 x 256 window | 24.94% | 25.66% |

seizurecheck's fixed-point photometry must resolve these gaps. Its luminance unit of 1/65,536 cd/m2 is
about 2,300 times finer than the smallest one.
