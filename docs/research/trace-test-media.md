# Trace test media

What the Trace Center's photosensitive epilepsy test media contain, how they state their expected
results, where they contradict themselves, and how far a prototype of psecheck's
[analysis model](../architecture/analysis-model.md) agrees with them.

- Media: [traceRERC/pse-test-media](https://github.com/traceRERC/pse-test-media), BSD-3-Clause,
  read at commit `ef78542aad496827f25064f57aaf13d6a741ba75` of 2026-09-09.
- Proposal text: [traceRERC/pseGuidelines](https://github.com/traceRERC/pseGuidelines),
  CC BY 4.0, read at commit `48d0c20f22a3333f64f444159b52c8c9eb097c71` of 2024-12-17.
- Read on 2026-11-13. Every number on this page is from those two commits.
- psecheck keeps a copy of the definitions, lists, masks and patterns in
  `crates/psecheck-testgen/vendor/`
  ([ADR 0040](../adr/0040-vendor-the-trace-center-test-definitions.md)) and renders them in Rust
  ([ADR 0041](../adr/0041-render-trace-definitions-in-rust-and-check-them-against-traces-generator.md)).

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

The renderer in `psecheck-testgen` reproduces steps 1 to 5 and gives frames in memory. The frames
must also reach psecheck as sRGB content: as RGB, or in a file tagged with the sRGB transfer
function. A file tagged as BT.709 video is decoded with BT.1886 under ITU-R and with Ofcom's table
under Ofcom, and Trace's lists no longer hold. With a 2.4 power, which is BT.1886 with a black
level of 0, 105 of the 138 broadcast expectations agree instead of 137.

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
below, and psecheck's tests read the lists.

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
keys. `TraceMedia::contradictions` in `psecheck-testgen` returns those 67, and a test pins them.

Other defects in the objects: the key `itu_r1702_4` matches no published edition of BT.1702;
`wcagc_30fps_area03/a004f021` has the value `s` for `wcag2_2`; `trace24_30fps_01/f001f034` has
`pass - small area` under three keys. The scene set's objects read `pass` throughout.

### Lists

- **Combined sets, inverted headers.** In `broadcast_30fps_combo01` and `trace24_30fps_combo01`
  the columns are named `pass_luminance` and `pass_red`, but `TRUE` marks a kind that fails:
  `f003_001fb, TRUE, TRUE, fail_both`.
- **`trace24_30fps_sync01`, two rows swapped.** The list marks `05m70f007_05n30ff007` as failing
  and `05m90f033_05n10f033` as passing on area. The first has one transition a frame late, so its
  sub-areas never add up. The second has both sub-areas in step. The set's README, the file names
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
- **WCAG masks `f011` and `f012`.** `f011_on_341x256` has 21,282 pixels and `f012_on_341x256`
  21,402. A quarter of a 341 x 256 window is 21,824. Both masks fit in a box of 338 x 252 pixels, of
  which they fill 24.99% and 25.13%. The four videos built on them, `wcagc_30fps_area01/f011f014`,
  `area02/f012fr014`, `area03/f011f005` and `area03/f012fr013`, are listed as failing and stay below
  the limit at 24.38% and 24.52%. The counts are the pixels whose alpha is not 0 in
  `f011_on_341x256_fhd.png` and `f012_on_341x256_fhd.png` under
  `crates/psecheck-testgen/vendor/pse-test-media/area_patterns/25pct_341x256/`, at the vendored
  commit; `a011_on_341x256_fhd.png` there, which the lists mark as passing, has the same 21,282
  pixels as `f011`, spread over a box of 383 x 257.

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

| Topic | One source | Another source | psecheck |
| --- | --- | --- | --- |
| HDR contrast limit in ITU-R BT.1702-3 | Annex 1 Guideline 1: "more than 1/17" | Annex 2 Figure 3 note 2: "1/17 or more"; the Trace proposal and WCAG: 1/17 or greater | each rule set follows its own text; ITU-R follows Guideline 1 |
| Red chromaticity boundary | ISO 5.2.3 and WCAG: more than 0.2 | Trace proposal: 0.2 or greater | each rule set keeps its own |
| Area boundary | the standards: more than 25% | Harding FPA's page on interpreting its results: at least 25%; Trace's mask README: 25% or more | the standards' texts |
| Ofcom's screen | footnote 1: gamma 2.2 | its own voltage table, which is not a pure 2.2 power | the table |
| ITU-R pacing at 60 Hz | 334 ms | 10 frames at 30,000/1,001 per second are 333.67 ms | the one-second rule decides; both pass |
| NHK/JBA percentages | the guideline's HDR reading: 20 and 40 cd/m2 | Harding FPA: 20 IRE of the signal | the guideline |
| Red share | Trace's combined-set README: "gamma corrected" | its colour table, ISO Annex C, WCAG: linear | linear |

## Prototype

The prototype was a Python script with numpy and Pillow. It read the definitions, built each
video's frames in memory at 1920 x 1080 as regions of constant colour with exact pixel counts,
and evaluated candidate measurement rules on them. It is not part of the repository and no longer
exists, so the tables below can't be run again. psecheck itself holds the first table today:
`agreement_per_set` in `crates/psecheck-core/tests/flash/trace.rs` asserts the same agreement
per set, apart from the scene set, on every listed video run through `psecheck-core`, and
`every_trace_expectation_is_met_or_listed_as_not_met` there fails when a video disagrees with its
list other than the 11 expectations of nine videos in `NOT_MET`, or when one of those starts to
agree. The candidate rules were measured on the prototype alone. The nearest values to each limit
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
| `broadcast_30fps_01` | ITU-R, Ofcom, ISO | 40 | 40 | |
| `broadcast_30fps_combo01` | ITU-R, Ofcom, ISO | 14 | 14 | |
| `broadcast_30fps_inf01` | ITU-R, Ofcom, ISO | 10 | 10 | |
| `broadcast_30fps_inf02` | ITU-R, Ofcom, ISO | 10 | 9 | `f003tf01_f005ico01`: wrong background in the definition |
| `broadcast_30fps_red01` | ITU-R, Ofcom, ISO | 18 | 18 | |
| `broadcast_30fps_red02` | ITU-R, Ofcom, ISO | 30 | 30 | |
| `wcagc_30fps_area01` | WCAG | 12 | 11 | `f011f014`: mask below 25% |
| `wcagc_30fps_area02` | WCAG | 12 | 11 | `f012fr014`: mask below 25% |
| `wcagc_30fps_area03` | WCAG | 12 | 10 | `f011f005`, `f012fr013`: masks below 25% |
| `trace24_30fps_01` | Trace 2024 | 54 | 54 | |
| `trace24_30fps_area_combo01` | Trace 2024 | 20 | 20 | |
| `trace24_30fps_combo01` | Trace 2024 | 14 | 14 | |
| `trace24_30fps_inf01` | Trace 2024 | 16 | 14 | `f003cr013a_a004fr013`, `f011cr013a_f007cr013`: pattern `cr013alt` |
| `trace24_30fps_red01` | Trace 2024 | 18 | 18 | |
| `trace24_30fps_red02` | Trace 2024 | 30 | 30 | |
| `trace24_30fps_sync01` | Trace 2024 | 8 | 6 | `05m70f007_05n30ff007`, `05m90f033_05n10f033`: rows swapped in the list |
| `scene_30fps_0p1rl` | scene-change logic of NHK/JBA rule 2 with Trace's 0.1 threshold | 12 | 12 | |

Totals: ITU-R 137 of 138, Ofcom 137 of 138, ISO 137 of 138, WCAG 48 of 52, Trace 2024 172 of 176.
ITU-R, Ofcom and ISO give the same result on every definition, because for 8-bit sRGB content at
30 frames per second their rule sets differ in nothing that can show. All nine disagreements are
the errors in the media described above. With those nine corrected the model agrees with every
listed result.

### Candidate rules

Each row changes one thing in the chosen model and counts agreement again: 138 broadcast
expectations, 52 for WCAG, 176 for the Trace proposal.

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

psecheck's fixed-point photometry must resolve these gaps. Its luminance unit of 1/65,536 cd/m2 is
about 2,300 times finer than the smallest one.
