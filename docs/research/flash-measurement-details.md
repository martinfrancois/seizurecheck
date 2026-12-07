# Flash measurement details the standards leave open

Gathered on 2026-11-13, during the design interview, to find a published source for each measurement
detail the standards do not settle (step 1 of the procedure in
[ADR 0015](../adr/0015-four-step-procedure-for-interpretations.md)). A research run read the Trace proposal and gap
paper, the Luma paper, Harding FPA manuals and FAQ, the PEAT user guide, the EA IRIS source code,
the Apple VideoFlashingReduction code, the FFmpeg filter source, a Vidcheck patent, the 2006
Japanese guideline text, ITU-R BT.1702-3, the Ofcom notes, and medical reviews (Fisher 2005 and
2022, Harding 2005).

Status marks: VERIFIED means the source at the given address (or the named copy) was read and says
what the row reports. UNVERIFIED means only an abstract, a citation in another paper, or nothing was
found. The evidence is thinnest on motion, noise and grain (section 4) and on how tools map code
values to cd/m2 (section 7): no tool publishes thresholds or algorithms there.

Short names used in the tables:

- "Trace paper": Jordan and Vanderheiden 2024, author manuscript at
  https://pmc.ncbi.nlm.nih.gov/articles/PMC11872230/
- "Trace proposal": https://github.com/traceRERC/pseGuidelines (`pseGuidelines.md`)
- "Harding FAQ": https://www.hardingfpa.com/technical-support/how-to-interpret-hardingfpa-results/
- "Harding X manual 4.0": the HardingFPA-X User's Manual 4.0, read on 2026-11-13. Its address on
  hardingfpa.com answered HTTP 404 on 2026-12-07, and web.archive.org had no capture of it under
  hardingfpa.com that day.
- "Harding manual" without a version: the Harding FPA manuals listed in [sources](sources.md)
- "Luma paper": Topaloglu 2022, archived at
  https://web.archive.org/web/20240218211449/https://www.includia.com/luma-paper.pdf
- "IRIS": https://github.com/electronicarts/IRIS (version 1.1.0)
- "ISO draft": E DIN EN ISO 9241-391:2014-04, the owner's copy, not in this repo (clause numbers
  only; see [the ISO digest](../standards/iso-9241-391-provisional.md))

## 1. Transition speed and frame rate

| Source | Says | Status |
|---|---|---|
| Trace proposal | "A slow change … that takes more than 66 ms to reach or exceed the critical transition difference does not count" | VERIFIED |
| Trace paper | "No guidelines specify the timeframe over which a flash transition may occur"; with PEAT, "two-frame transitions fail and three-frame transitions do not" (no frame rate given) | VERIFIED |
| IRIS `Flash.cpp`, `Flash.h` | Adds up same-sign frame-mean differences and resets on a sign change; `TIME_WINDOW = 1.0`, so a ramp can last up to 1 s | VERIFIED |
| Luma paper | A per-pixel transition runs from a stored start state to the next extremum: "the transition can start earlier then frame k-1". No time limit | VERIFIED |
| [Apple VideoFlashingReduction](https://github.com/apple-aiml-research/VideoFlashingReduction) v1.0 | No transitions at all. Filters the frame-average luminance and snaps to the nearest of "24, 25, 30, 50, 60, 90, 120 Hz" | VERIFIED |
| Harding X manual 4.0 | Accepted analysis rates: "24,25,29.97,30,50,59.94,60". Nothing on 120 fps or variable frame rate | VERIFIED |
| IRIS `VideoAnalyser.cpp` | File mode assumes a constant rate (`1000*numFrames/fps`). The time-based frame manager is used only in real-time mode | VERIFIED |
| Fisher 2005, PMID 16146439 (Europe PMC abstract) | "Frequencies of 15-25 Hz are most provocative, but the range is 1-65 Hz" | VERIFIED |
| Fisher 2022, Epilepsia ([Essex repository copy](https://repository.essex.ac.uk/34275/)) | "3-60 (particularly 15-20) Hz" | VERIFIED |
| Trace paper, citing Harding and Jeavons 1994 | Response rate peaks near "16 Hz"; "At 65 Hz, only 4% of people responded" | VERIFIED as a citation; the book itself UNVERIFIED |
| ISO draft, clause 5.2.1 | Counts more than 3 and fewer than 65 flashes in any one second. It gives no derivation for 65 | VERIFIED |
| Sine versus square flicker | Two searches found no study comparing the two for flicker. One review covers gratings only | UNVERIFIED |

- Best-supported reading: a transition is an accumulated monotonic change that reaches the threshold
  within 66 ms (Trace). The ISO bound of 65 most likely comes from the Harding and Jeavons data
  echoed in Fisher 2005's "1-65 Hz"; no source states this outright.
- No published value for: how slow a ramp may be in Harding, ITU, WCAG or ISO; variable frame rate
  handling; sine versus square risk.

## 2. Accumulating luminance into a transition

| Source | Says | Status |
|---|---|---|
| WCAG 2.2 Understanding 2.3.1 | A transition is the change "between adjacent peaks and valleys in a plot of relative luminance … against time" | VERIFIED |
| Harding FAQ | "identifies a transition of at least 20cd/m2 at pixel level after compensation for motion and noise and then searches for an opposing transition"; "Each upward step represents a transition gained between two frames" | VERIFIED |
| ITU-R BT.1702-3 Annex 3, Fig. 4 | A block named "Flicker measurement", with no definition | VERIFIED |
| IRIS | Monotonic accumulation of the frame mean, threshold ±0.1 | VERIFIED |
| Luma paper | Per-pixel extremum test, then start state to extremum | VERIFIED |

- Best-supported reading: per-pixel peaks and valleys (WCAG), bounded by Trace's 66 ms.
- No published value for: Harding's exact accumulation rule.

## 3. Spatial handling

| Source | Says | Status |
|---|---|---|
| Harding manual | "all video feeds are resized and analysed in 16:9 format"; the diagnostic counts transitions seen by "the most active 25% of the image frame" | VERIFIED |
| Harding manual, frame masks | The mask colour is "the number of transitions which each pixel has experienced in the most recent second". So it is a per-pixel count, connectivity is not required, and the same pixels must keep flashing | VERIFIED |
| ITU-R BT.1702-3 Annex 3 | "Spatial filter: Reduce spurious detection due to noise and fine patterns" | VERIFIED |
| WCAG glossary | "adding up the contiguous area that is flashing simultaneously within any 10 degree angle of view" | VERIFIED |
| Trace proposal | Areas are added when they transition "in the same direction within 20 ms" | VERIFIED |
| IRIS | Gate on `countNonZero(diff) >= 25%` of the frame, then a whole-frame mean. An optional resize is off by default (proportion 0.2 when enabled) | VERIFIED |
| Luma paper | A box filter before analysis so fine checkerboards are ignored; a 10° sliding window (160 x 120 at 480 x 360). A test checkerboard of 15 x 11 px squares passed | VERIFIED |
| [FFmpeg `vf_photosensitivity.c`](https://github.com/FFmpeg/FFmpeg/blob/master/libavfilter/vf_photosensitivity.c) | `GRID_SIZE 8` cell averages | VERIFIED |
| [Vidcheck patent US10911797B2](https://patents.google.com/patent/US10911797B2/en) | Averages over a grid of sub-areas; "the actual number of sub-areas is not particularly significant" | VERIFIED |

- Best-supported reading: per-pixel transition counts after a low-pass filter sized to 0.1° (Luma's
  approach to the WCAG fine-pattern exception).
- No published value for: Harding's analysis resolution or filter kernel.

## 4. Motion, noise and grain

| Source | Says | Status |
|---|---|---|
| ITU-R BT.1702-3 Annex 3 | "Motion estimation" and "Motion compensation: Reduce spurious detection due to panning and object motion" | VERIFIED |
| [Harding data sheet (V3.4), archived copy of 2024-08-10](https://web.archive.org/web/20240810221633/https://www.hardingfpa.com/assets/Downloads/WEB%20Harding%20Data%20Sheets_Analysis%20Algorithms.pdf) | "robust to motion, image noise and other non-flash activity" | VERIFIED |
| Harding manual | A "camera pan or zoom etc can steadily increase the number of transitions" | VERIFIED |
| Trace paper | "no specific, actionable guidance available on motion compensation thresholds"; quotes Binnie: "running feet, trains passing, … fast pans" | VERIFIED; Binnie 2002 itself UNVERIFIED |
| IRIS, Vidcheck patent | No motion handling. The patent text has zero hits for "motion" | VERIFIED |

- Best-supported reading: compensate for motion before measuring, as ITU Annex 3 sketches, without
  claiming any standard threshold.
- No published value for: any motion or noise threshold or algorithm. This gap goes to step 2 of
  [ADR 0015](../adr/0015-four-step-procedure-for-interpretations.md), measured on harmless footage.

## 5. Scene cuts and the Japanese rules

| Source | Says | Status |
|---|---|---|
| Harding manual and FAQ | A "scene change" is where "80% of the image has seen a significant luminance transition of 20IRE units or more … maximum allowable number of transitions is reduced from 6 down to 3" | VERIFIED |
| NHK/JBA guideline, 2006 text ([cable operator's copy](https://www.tcnet.ne.jp/wp-content/uploads/community_ch/broadcasting-plan-standard/standard_Exhibit.pdf)) | Rule 1(3): "１秒間に５回を限度とし、かつ、輝度変化を 20 パーセント以下に抑える。加えて、連続して２秒を超える使用は行わない" (at most 5 flashes per second, luminance change kept to 20% or less, and never for more than 2 seconds in a row). Rule 2: "輝度変化が 20 パーセントを超える急激な場面転換" (abrupt scene changes with a luminance change above 20%) | VERIFIED |
| Harding settings | Selectable standard "Japan NAB 2006" | VERIFIED |

- Best-supported reading: for Rule 2, use 20 IRE over 80% of the frame (Harding). IRE is the
  broadcast scale where 0 is black and 100 is white.
- No published value for: how Harding implements the 10% rule or the "5 flashes per second for 2 s"
  tier, or how it maps 10% and 20% to cd/m2.

## 6. Extended flashing

| Source | Says | Status |
|---|---|---|
| Harding manual | Warnings of 0.3 or 0.4 "for at least 80% of the most recent 5 seconds" | VERIFIED |
| Harding FAQ | "persists for more than 4 seconds … deactivated during a full failure" | VERIFIED |
| [PEAT user guide](https://trace.umd.edu/?p=719) | "at least one third of that required for ITC/Ofcom failure in at least 80% of the images" over any 5 s | VERIFIED |
| IRIS config and README | Frames with 4 to 6 transitions per second must fill at least 4 s of a 5 s window | VERIFIED |
| Trace paper | The three standards "mention extended flashing … but none give any thresholds" | VERIFIED |

- Best-supported reading: near-limit activity in at least 80% of a 5 s window.
- No published value for: Harding's warning band in physical units.
- How seizurecheck treats it: [ADR 0035](../adr/0035-extended-flashing-is-a-warning.md).

## 7. Luminance mapping

| Source | Says | Status |
|---|---|---|
| ITU-R BT.1702-3 Table 1 | BT.1886 curve, V = (D−64)/876, peaks of 200 (SDR), 1,000 (HLG) and 10,000 (PQ) cd/m2 | VERIFIED |
| Ofcom Annex 1 footnotes | "gamma of 2.2", "200 cd.m-2" | VERIFIED |
| Trace proposal | BT.1886 with Lw = 200 and Lb = 0; PQ and HLG with a 200 cd/m2 reference; "Luma … is not the same as relative luminance" | VERIFIED |
| IRIS | sRGB curve through a lookup table, Rec. 709 weights | VERIFIED |
| Apple VideoFlashingReduction, MATLAB code | `(RGB/255).^2.2` with 0.299/0.587/0.114 weights, default 100 nits | VERIFIED |
| Harding | Nothing published on range, matrix, HLG/PQ or black level | UNVERIFIED |

- Best-supported reading: ITU Table 1 and BT.1886 at 200 cd/m2, with a black level of 0.
- No published value for: flare, or limited versus full range handling in any tool.

## 8. Interlaced material

| Source | Says | Status |
|---|---|---|
| ITU-R BT.1702-3 Annex 3 | De-interlace first; "Fine horizontal stripes can cause flicker in interlace images" | VERIFIED |
| Harding manual | Reports field order ("assumed" when the flags are missing). The method is not described | VERIFIED |
| Trace paper | "Many analysis tools do a frame-by-frame or field-by-field comparison" | VERIFIED |

- No published value for: Harding's de-interlacing method.

## 9. Overscan

| Source | Says | Status |
|---|---|---|
| Ofcom Annex 1, note 3 | "3.5% ± 1%". ITU-R BT.1702-3 Note 4 prints "3.5% to ±1%", which looks like a typo | VERIFIED |
| Harding | Active Area options "Full, 43, 149, 149lb, 169" are aspect-ratio crops, not overscan | VERIFIED |
| IRIS, Luma, PEAT | Analyse the whole frame | VERIFIED |

- No published value for: any tool trimming an overscan border.
- How seizurecheck treats it: [ADR 0036](../adr/0036-analyse-the-whole-frame.md).

## 10. Disagreements between tools

| Source | Says | Status |
|---|---|---|
| Harding manual | V3 is "more lenient to complex, rapid motion … but more strict to … powerful, localised flashing"; material "re-encoded at a different frame rate, will usually have a different number of failed frames"; a codec change means results may differ | VERIFIED |
| [DPP PSE device list v3.4.1](https://clearcast.co.uk/wp-content/uploads/2024/02/DPP-Supplement-PSE-Test-Devices-v3.4.1-1.pdf) | The 2018 ITU revision is "a further step in reducing the inconsistencies between devices" | VERIFIED |
| DPP012 v2.0 | Supply a certificate "to prevent multiple tests with different results" | VERIFIED |
| Trace paper | Apple and IRIS do not "strictly follow any of the international standards" | VERIFIED |

- Best-supported reading: motion handling, transition duration, frame rate and decoding are the
  documented sources of different verdicts.
- No published value for: head-to-head accuracy figures.
