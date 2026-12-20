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
values to cd/m2 (section 7). The Harding FPA's maker published limits for motion and for the size of
a region in 2004, and some tools show their luminance curve. No other thresholds or algorithms of a
tool were found there.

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
- "ISO draft": E DIN EN ISO 9241-391:2014-04, martinfrancois's copy, not in this repo (clause
  numbers only). Its rows hold for the published ISO 9241-391:2016 too, whose 5.2.1 c) has the same
  count; see [the ISO digest](../standards/iso-9241-391-2016.md)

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
| Trace paper, citing Harding and Jeavons 1994 | Response rate peaks near "16 Hz"; "At 65 Hz, only 4% of people responded" | VERIFIED, and checked against the book (next row) |
| Harding and Jeavons 1994, ISBN 1 898683 02 6, p. 87, Figs 4.16 and 4.17 | Share of 170 patients with a photoparoxysmal response at each flash rate: 3% at 3, 11% at 5, 65% at 10, 89% at 16, 84% at 20, 75% at 25, 72% at 30, 49% at 50, 15% at 60, 4% at 65 per second. No rate between 30 and 50 was tested. The upper limits of single patients reach about 80 per second; the testing started at 80 and went down (p. 42). The authors put 100 Hz above every known limit (p. 90). These are the numbers behind Binnie et al. 2002 Fig. 1 | VERIFIED (book read 2026-12-07) |
| Harding and Jeavons 1994, p. 88, Table 4.2 | Of 116 patients with seizures from television, 85% responded at 25, 79% at 30, 61% at 50 and 22% at 60 flashes a second | VERIFIED |
| ISO draft, clause 5.2.1 | Counts more than 3 and fewer than 65 flashes in any one second. It gives no derivation for 65 | VERIFIED |
| Sine versus square flicker | No study found compares the two for flicker at equal energy. Both provoke: flicker need not come in brief flashes, and light that varies as a sine wave or a square wave between equal bright and dim periods can provoke (Wilkins 1995, *Visual Stress*, ISBN 0 19 852174 X, p. 9). Takahashi and Tsukahara 1976 ([doi 10.1016/0013-4694(76)90040-7](https://doi.org/10.1016/0013-4694(76)90040-7)) provoked all 14 of their patients with flicker that was close to a sine wave (pp. 125 to 128) | VERIFIED (read 2026-12-07) |

- Best-supported reading: a transition is an accumulated monotonic change that reaches the threshold
  within 66 ms (Trace). The ISO bound of 65 most likely comes from the Harding and Jeavons data
  echoed in Fisher 2005's "1-65 Hz"; no source states this outright.
- The maker of the Harding FPA asked in 2004 for a step of at least 6 cd/m2 between two frames
  inside a transition of 20 cd/m2 ([explanatory
  notes](https://web.archive.org/web/20050512043123/http://hardingfpa.co.uk:80/documents/explanatory_notes.pdf),
  section 3 (i)). It cites a verbal communication by Harding.
- No published value for: how slow a ramp may be in the current Harding FPA, ITU, WCAG or ISO;
  variable frame rate handling; sine versus square risk at equal energy.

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
| Luma paper | A box filter before analysis so fine checkerboards are ignored; a 10° sliding window (160 x 120 at 480 x 360). A test checkerboard of 15 x 11 px squares passed. By the paper's own window these are about 0.9 degree. The paper takes 16 x 12 px for 0.1 degree and does not state the size of the filter | VERIFIED |
| [FFmpeg `vf_photosensitivity.c`](https://github.com/FFmpeg/FFmpeg/blob/master/libavfilter/vf_photosensitivity.c) | `GRID_SIZE 8` cell averages | VERIFIED |
| [Vidcheck patent US10911797B2](https://patents.google.com/patent/US10911797B2/en) | Averages over a grid of sub-areas; "the actual number of sub-areas is not particularly significant" | VERIFIED |

- Best-supported reading: per-pixel transition counts after a low-pass filter sized to 0.1°, the size
  the WCAG fine-pattern exception names. Luma filters for the same exception, but its paper sizes the
  exempted squares at about 1° by its own 10° window (page 7).
- No published value for: Harding's analysis resolution or filter kernel, and the size of Luma's
  filter.

## 4. Motion, noise and grain

| Source | Says | Status |
|---|---|---|
| ITU-R BT.1702-3 Annex 3 | "Motion estimation" and "Motion compensation: Reduce spurious detection due to panning and object motion" | VERIFIED |
| [Harding data sheet (V3.4), archived copy of 2024-08-10](https://web.archive.org/web/20240810221633/https://www.hardingfpa.com/assets/Downloads/WEB%20Harding%20Data%20Sheets_Analysis%20Algorithms.pdf) | "robust to motion, image noise and other non-flash activity" | VERIFIED |
| [Explanatory notes of the Harding FPA's maker](https://web.archive.org/web/20050512043123/http://hardingfpa.co.uk:80/documents/explanatory_notes.pdf), 2004, section 3.1.1 (ii) | Changes from motion are generally exempt, because the viewer follows what moves. A move of up to 1/8 of the screen from one frame to the next is taken out before the flash analysis. A faster move is taken out up to that limit | VERIFIED |
| The same notes, section 3.1.1 (i) | Flashing without spatial correlation, such as noise, is no flash failure. A region counts when it is connected and at least one degree square, 1/75 of a 4:3 screen | VERIFIED |
| Harding manual | A "camera pan or zoom etc can steadily increase the number of transitions" | VERIFIED |
| Trace paper | "no specific, actionable guidance available on motion compensation thresholds"; quotes Binnie: "running feet, trains passing, … fast pans" | VERIFIED; Binnie et al. 2002 ([doi 10.5594/J15330](https://doi.org/10.5594/J15330)) lists these as false alarms of its broadcast survey (p. 327) |
| IRIS, Vidcheck patent | No motion handling. The patent text has zero hits for "motion" | VERIFIED |

- Best-supported reading: compensate for motion before measuring, as ITU Annex 3 sketches, without
  claiming any standard threshold.
- The explanatory notes give the one published limit for motion. They give no way to tell a motion
  from lights that are lit in turn, and no tolerance. Whether the current analyser still uses that
  limit is not published. [The ninth attempt](motion-ninth-attempt.md) says what follows.
- No published value for: a noise threshold, or an algorithm that finds the motion.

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
| [Harding HD manual 3.6.0](https://web.archive.org/web/20261101001300/https://www.hardingfpa.com/assets/Downloads/HardingFPA-HD-Users-Manual.pdf#page=86), page 86 | An "extended failure" occurs when warnings of 0.3 or 0.4 last "for at least 80% of the most recent 5 seconds" | VERIFIED |
| Harding FAQ, question 19 | An "extended failure" may occur when activity close to failure "persists for more than 4 seconds"; it is "deactivated during a full failure" | VERIFIED |
| [Cerify manual 7.7](https://download.tek.com/manual/Cerify-Automated-Video-Content-Verification-System-User-Manual-V7.7.pdf#page=122), page 110 | Runs Harding's engine. "Extended" is one of its four kinds of failure: flashing close to failure for more than 80% of the frames in the most recent 5 s | VERIFIED, read 2026-12-23 |
| [ASA adjudication, Dolce & Gabbana, 1 August 2007](https://web.archive.org/web/20081122223606/http://www.asa.org.uk/asa/adjudications/Public/TF_ADJ_42945.htm) | Ofcom: the Harding test includes an "Extended Failure test" by its own definition, and there are no agreed limits for extended flashing | VERIFIED, read 2026-12-23 |
| [PEAT user guide, section 8](https://trace.umd.edu/photosensitive-epilepsy-analysis-tool-peat-user-guide/) | "at least one third of that required for ITC/Ofcom failure in at least 80% of the images" over any 5 s | VERIFIED |
| IRIS config and README | An "extended flash failure": frames with 4 to 6 transitions per second fill at least 4 s of a 5 s window | VERIFIED |
| Trace paper | The three standards "mention extended flashing … but none give any thresholds" | VERIFIED |
| Takahashi and Tsukahara 1976, [doi 10.1016/0013-4694(76)90040-7](https://doi.org/10.1016/0013-4694(76)90040-7), Tables I to III | Responses to red flicker of 15 c/s began 0.4 to 4.2 s after the flicker started, on average 1.4 to 1.6 s | VERIFIED (read 2026-12-07) |
| Harding and Jeavons 1994, ISBN 1 898683 02 6, pp. 86, 91, 94 | At 58 flashes a second one response began in the second second. Long stimulation was one of three causes of tonic-clonic seizures during testing. In 36 patients every response longer than 3 s came with clinical signs | VERIFIED (read 2026-12-07) |
| Wilkins 1995, ISBN 0 19 852174 X, p. 9 | The longer the stimulation, the greater the chance of a seizure; for safety reasons no study measured how much | VERIFIED (read 2026-12-07) |
| Harding FAQ, questions 4 and 5 | Flashing above 3 Hz with changes of at least 20 cd/m2 over less than 25% of the screen can draw a warning. The extended test counts warning levels 0.3 and 0.4 | VERIFIED (read 2026-12-20) |
| PEAT 1.6, run by martinfrancois on generated clips on 2026-12-06 ([issue 444](https://github.com/martinfrancois/seizurecheck/issues/444)) | A white box on black, 960 by 540 at 30 frames per second, 3 frames white and 3 black for 10 s: at 1.99% of the frame "Passed (Caution)" with an extended-flash warning from 0:04.90 to the end; at 1.04% no warning | VERIFIED (his measurement, as reported on the issue) |
| Parra et al. 2007, [doi 10.1093/brain/awm103](https://doi.org/10.1093/brain/awm103) | Mean latency of the photoparoxysmal response 0.55 s for white flicker, 0.79 s for single colours, 1.44 s for alternating colour pairs, in 25 colour-sensitive patients | VERIFIED (p. 1683, read 2026-12-20) |
| Takahashi and Tsukahara 1980, [doi 10.1620/tjem.130.273](https://doi.org/10.1620/tjem.130.273) | Red flicker at 15 Hz and 20 cd/m2 elicited a photoconvulsive response in 65 of 72 selected patients, with a mean latency of about 2.3 s | VERIFIED (pp. 273, 275 to 277, reciprocal of mean latency 0.43 per second, read 2026-12-20) |

- Best-supported reading: near-limit activity in at least 80% of a 5 s window.
- The maker's notes of 2004 (section 2) call flashing extended when it reaches a third of what a
  failure needs in at least 80% of the images of 5 s ([explanatory
  notes](https://web.archive.org/web/20050512043123/http://hardingfpa.co.uk:80/documents/explanatory_notes.pdf)).
  PEAT's guide has the same numbers.
- No published value for: the warning band of the current Harding FPA in physical units, or the smallest area that
  Harding FPA's or PEAT's warning band starts at.
- How seizurecheck treats it: [ADR 0035](../adr/0035-extended-flashing-is-a-warning.md),
  [ADR 0448](../adr/0448-extended-flashing-times-red-flashes-apart-from-luminance-flashes.md) and
  [ADR 0472](../adr/0472-extended-flashing-counts-small-areas-over-the-count-limit.md).

## 7. Luminance mapping

| Source | Says | Status |
|---|---|---|
| ITU-R BT.1702-3 Table 1 | BT.1886 curve, V = (D−64)/876, peaks of 200 (SDR), 1,000 (HLG) and 10,000 (PQ) cd/m2 | VERIFIED |
| Ofcom Annex 1 footnotes | "gamma of 2.2", "200 cd.m-2" | VERIFIED |
| Trace proposal | BT.1886 with Lw = 200 and Lb = 0; PQ and HLG with a 200 cd/m2 reference; "Luma … is not the same as relative luminance" | VERIFIED |
| IRIS | sRGB curve through a lookup table, Rec. 709 weights | VERIFIED |
| Apple VideoFlashingReduction, MATLAB code | `(RGB/255).^2.2` with 0.299/0.587/0.114 weights, default 100 nits | VERIFIED |
| Harding | The explanatory notes of 2004, linked in section 4 of this page, assume a gamma of 2.2 in their introduction. Nothing published on range, matrix, HLG/PQ or black level | The gamma: VERIFIED. The rest: UNVERIFIED |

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
| 2001 ITC guidance, as printed by Binnie et al. 2002, [doi 10.5594/J15330](https://doi.org/10.5594/J15330), p. 327 | The overscan applies per picture edge, as a share of the picture's width or height, citing EBU R95 | VERIFIED (read 2026-12-07) |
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
