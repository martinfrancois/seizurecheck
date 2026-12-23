# Regular pattern hazards

Gathered on 2026-11-13, during the design interview, after martinfrancois chose to check regular
patterns in version 1 ([ADR 0012](../adr/0012-regular-patterns-in-version-1.md)). A research run
read the medical literature on pattern-sensitive epilepsy (full texts where open copies existed,
otherwise abstracts), the consensus guideline papers of 2005, the Harding FPA HD manual, the EA IRIS
pattern detector source, PEAT's guide, vendor pages, ITU-R BT.500-15, the Ofcom notes, ITU-R
BT.1702-3, the ISO 9241-391 draft and Japanese broadcaster papers. It also scanned Ofcom broadcast
bulletins for pattern rulings.

Status marks: VERIFIED means the source was read and says what the row reports, with the extent
noted (abstract only, full text). UNVERIFIED means no copy could be reached or the claim comes from
a search snippet.

One fact sets the scope. No guideline defines "clearly discernible", "regular" or how to measure
pattern area, and no public pattern test video exists. The science gives usable numbers for spatial
frequency, contrast, luminance, motion, orthogonal structure and onset time. Viewing distance has to
be an explicit assumption ([ADR 0022](../adr/0022-pattern-viewing-distance-default.md)).

## 1. Science

| Source | What it says | Status |
|---|---|---|
| Wilkins, Darby, Binnie 1979, Brain 102:1 ([PubMed 106922](https://pubmed.ncbi.nlm.nih.gov/106922)) | "The optimum spatial frequency lies between 1 and 4 cycles/degree in every patient tested"; risk "increases dramatically as contrast is increased from 0.2 to 0.4"; "Red/green gratings at isoluminance fail to induce paroxysmal activity"; orientation is not consistent across the group but "individual patients can show marked orientation selectivity"; "patterns that stimulate more than one orientation system are less epileptogenic"; risk goes from near 0 to near 1 when angular size doubles | VERIFIED (full text, [doi 10.1093/brain/102.1.1](https://doi.org/10.1093/brain/102.1.1), read 2026-12-07) |
| Wilkins, Emmett, Harding 2005, Epilepsia 46(8) ([DOI](https://doi.org/10.1111/j.1528-1167.2005.01405.x), Wayback Machine PDF) | Fig. 1 risk curve for square-wave gratings: y = 0.382L³ − 2.020L² + 1.285L + 0.839, L = log10(cpd). Evaluated during the research: peak at 2.25 cpd, at least 50% of patients at risk from 0.63 to 9.8 cpd, zero outside 0.41 to 18.5 cpd. Area: "no patient is affected when <8% of the cortex is stimulated". Luminance: risk is linear in log luminance "in the range 10–200 cd/m2". Duration: "rare indeed for a paroxysmal response to pattern to have occurred in <0.5 s. The latency is typically in the order of 1–2 s". Motion: changing patterns are "approximately twice as likely to evoke seizures as stationary patterns". Detection: "stripes that differ by >3 cd/m2 are potentially a problem"; "energy in orthogonal orientations acts to decrease rather than increase the epileptogenic potential" | VERIFIED (full text) |
| Binnie et al. 1985 ([PubMed 2408857](https://pubmed.ncbi.nlm.nih.gov/2408857)) | "The oscillating gratings were most, and the drifting least, epileptogenic" | VERIFIED (abstract; the full text is the next row) |
| Binnie, Findlay, Wilkins 1985, full text ([doi 10.1016/0013-4694(85)91065-x](https://doi.org/10.1016/0013-4694(85)91065-x)), Table II | 10 patients, square-wave grating of 2 cycles per degree, 30 by 25 degrees, contrast 0.81, mean 93 cd/m2, 60 Hz display. Probability of a response: still 0.38; oscillating at 5, 10, 15, 20 Hz 0, 0.4, 0.97, 0.5; drifting at 2.5, 5, 7.5, 10 degrees per second 0, 0, 0.04, 0.04. The fastest drift moved a third of a period per frame. The two halves of the grating drifted in opposite directions toward the fixation point; drift of the whole field in one direction was not tested | VERIFIED (full text, read 2026-12-07) |
| Harding et al. 2005 consensus ([DOI](https://doi.org/10.1111/j.1528-1167.2005.31305.x), Wayback Machine full text), on moving patterns | Drifting patterns on television seem about as risky as still ones | VERIFIED (full text) |
| Wilkins, Emmett, Harding 2005 ([DOI](https://doi.org/10.1111/j.1528-1167.2005.01405.x), Wayback Machine PDF), on moving patterns | Two cases in which drifting patterns may have provoked seizures. A short freeze of the picture may be the cause, and in one of them the pattern may have flickered as it moved and changed its size. On a screen that redraws its picture a drift is hard to tell from a vibration | VERIFIED (full text, read 2026-12-23) |
| Fisher et al. 2005 review ([DOI](https://doi.org/10.1111/j.1528-1167.2005.31405.x)) | "~30% of flash-sensitive patients in the case of stationary patterns, and ~70% for vibrating patterns"; line spacing "4–40 min of an arc ... maximal at ~3 cycles per degree"; "vibrate the pattern at a frequency close to 20 Hz ... extremely provocative"; "Parallel lines or stripes are more seizure provoking than are wavy lines or polka-dot patterns". It names "duty cycle" as a parameter but gives no value | VERIFIED |
| Fisher et al. 2022 ([DOI](https://doi.org/10.1111/epi.17175), Essex repository copy) | "at least five clearly discernible oscillating stripes (eight if drifting smoothly) brighter than 50 candelas per square meter, enduring for over one-half second". It also says rules "employed in Britain and Japan" use 25% and 50 cd/m2. That is wrong: those numbers are the Wilkins 2005 proposal, not the Ofcom rule | VERIFIED |
| Wilkins, *Visual Stress* (1995), ISBN 0 19 852174 X | Duty cycle (4 patients, 3 cycles per degree, contrast 0.75, 300 cd/m2): probability about 0.25 with a light share of 20%, about 0.66 at 35% and 50%, about 0.45 at 70%, about 0.2 at 80% (p. 16, Fig. 2.9, read from the plot). Profile: sine gratings provoke; adding the third harmonic raises the effect, and a profile with the same harmonics in another phase acts alike, so contrast energy counts more than sharp edges (p. 14, one patient). Contrast gains little above 0.3 (pp. 17, 21). Mean luminance: group risk rises roughly with log luminance up to about 700 cd/m2 (p. 19, Fig. 2.12). Drift toward the centre of gaze is very unlikely to provoke at any speed (p. 31); oscillation and phase reversal at 10 to 20 a second are the worst (p. 34) | VERIFIED (chapter 2 read 2026-12-07) |

## 2. Consensus rule wording

| Source | Quote | Status |
|---|---|---|
| Harding et al. 2005 consensus ([DOI](https://doi.org/10.1111/j.1528-1167.2005.31305.x), Wayback Machine full text) | "subtend at the eye from the minimal-expected viewing distance a solid angle of >0.006 steradians, the luminance of the lightest stripe is >50 cd/m2, and the pattern is presented for ≥0.5 s ... no more than five light–dark pairs ... if the stripes change direction, oscillate, flash, or reverse in contrast; if the pattern is unchanging or smoothly drifting in one direction, no more than eight stripes". 0.006 sr is "∼10% of the central visual field or 25% of screen area at typical viewing distances" | VERIFIED |
| Wilkins 2005, proposed wording | Applies at more than a quarter of the screen, brightest stripe above 50 cd/m2, "repeatedly or for >0.5 s". Limits: 5 pairs if changing, 8 if stationary, 12 if drifting. Geometry assumed: 20-inch 4:3 or 24-inch 16:9 at 7H, 60 to 73 inch at 5H, "4 times picture height" called unusually close, screens "∼10 degrees at the eye" | VERIFIED |

The two disagree on drifting patterns: Harding's consensus allows 8 pairs, Wilkins proposes 12.

## 3. Tools

| Tool | Finding | Status |
|---|---|---|
| Harding FPA HD User's Manual 3.0.0 (a copy downloaded from Harding's site during the research, not in this repo; the [HD manual 3.6.0](https://web.archive.org/web/20261101001300/https://www.hardingfpa.com/assets/Downloads/HardingFPA-HD-Users-Manual.pdf) is public as an archived copy of 2026-11-01) | "Spatial mask data only appears for stationary, regular patterns ... Any spatial patterns which drift, or are not regular, or do not persist ... are excluded". Under Ofcom, patterns may "persist for up to half a second". Reports area % and contrast in cd/m2. Its example: 50 cd/m2 contrast "(limit 20 cd/m2)" and 46% area "(limit 40%)", passed because camera motion makes it exempt. Text or foreground objects "may cause the system to see fewer than 6 light-dark bars". It has a "pattern regularity limit" with no value given, and video is "analysed in 16:9 format". No mode-specific pattern rules are documented for ITU or Japan | VERIFIED |
| [Explanatory notes of the Harding FPA's maker](https://web.archive.org/web/20050512043123/http://hardingfpa.co.uk:80/documents/explanatory_notes.pdf), 2004, section 5 | A harmful pattern has light and dark stripes that clearly repeat, at 0.5 to 6 cycles per degree on a screen 10 degrees wide, for at least 0.5 s. Any light share and any profile count. Accepted are text in a standard font, elements on a square grid such as checkerboards, and patterns that flow smoothly. 10 degrees across a 4:3 screen is a distance of about 7.6 picture heights (our arithmetic). Whether the current version still uses the band is not published | VERIFIED, read 2026-12-23 |
| EA IRIS [`PatternDetection.cpp`](https://github.com/electronicarts/IRIS) (version 1.1.0) | Off by default (`PatternDetectionEnabled: false`). Steps: downscale 50% if width > 480; min-max normalise luminance to 8 bit; FFT; Otsu threshold on the log power spectrum; zero the peaks except a radius-5 disc around DC; inverse FFT; pixels where the original differs from the reconstruction by more than 50/255 form the pattern mask, which must cover at least 10% of the frame. Contours smaller than 0.155% of the frame are dropped; contours are grouped by `matchShapes` < 0.7; the largest group's size is the stripe count. Area is the minimum rotated bounding box of that group, compared at ≥25% for all motion types. Light luminance must be ≥0.25 relative. Fails after 0.5 s. It has no motion classification, no 40% stationary case, no 20 cd/m2 or 160 cd/m2 test, and the configured `RelativeDarkLuminanceThreshold` is never used | VERIFIED (source read) |
| PEAT ([user guide](https://trace.umd.edu/photosensitive-epilepsy-analysis-tool-peat-user-guide/)) | Flash only, no pattern analysis. Fisher 2022: "The Harding FPA additionally evaluates patterns" | VERIFIED |
| BATON, Venera, Vidchecker, Tektronix | BATON claims "pattern analysis conforming to ITU-R BT.1702" with no method published. Venera uses the CRS (Harding) engine. Vidchecker has marketing text only. Tektronix has a patent mentioning "20 nit" bar patterns | VERIFIED |
| Hitachi Flicker Check | The PDF is encrypted. "degree of matching to ITU pattern" comes only from a search snippet | UNVERIFIED |
| NHK 1998 detector (ITE Tech. Rep. 22.40, [J-STAGE](https://www.jstage.jst.go.jp/article/itetr/22.40/0/22.40_1/_article/-char/ja)) | Detects patterns of "0.5〜4 cycle/degree" at 4H using a 2D DFT on 16 x 16 blocks; a frame fails when periodic blocks exceed 30% of the screen; the authors call the values in-house and empirical | VERIFIED |
| Penacchio and Wilkins 2015 (St Andrews repository copy) | Fits a 1/f cone to the 2D Fourier amplitude spectrum, weighted by the Mannos-Sakrison contrast sensitivity curve. Gratings are "aversive at spatial frequencies in the range 0.5-20 cpd, and maximally so at ~3cpd". Explains about 27% of the variance in discomfort ratings. It measures discomfort, not seizure risk | VERIFIED |
| [gbaloch/pulse](https://github.com/gbaloch/pulse) (open source) | Scanline heuristic, self-described "experimental", uses 25% even for stationary patterns | VERIFIED |

## 4. Viewing geometry

| Source | Finding | Status |
|---|---|---|
| Ofcom notes, ITU-R BT.1702-3 Annex 2 | Only the BT.500 "home viewing environment" for luminance (peak white 200 cd/m2). Neither sets a viewing distance | VERIFIED |
| [ITU-R BT.500-15](https://www.itu.int/dms_pubrec/itu-r/rec/bt/R-REC-BT.500-15-202305-I!!PDF-E.pdf) Table 1-1 | Design viewing distance for 1920 x 1080 is 3.2H (31° horizontal) | VERIFIED |
| ISO 9241-391 draft, Annex E (martinfrancois's copy, not in this repo); Annex D of ISO 9241-391:2016 | Preferred viewing distance ranges from 160 to 450 cm | VERIFIED |

Calculation made during the research for a 1920 x 1080 picture (H is the picture height):

| Viewing distance | Pixels per degree | 1 to 4 cpd period | 0.41 to 18.5 cpd period | 0.006 sr as share of screen |
|---|---|---|---|---|
| 3.2H | 60 | 15 to 60 px | 3 to 147 px | 3.6% |
| 6H | 113 | 28 to 113 px | 6 to 276 px | 12% |

So "25% of screen" and "0.006 sr" only agree for the small-television geometry of 2005. On an HD
screen viewed at its design distance they differ by a factor of about 7.

## 5. Test material and cases

traceRERC/pse-test-media has no stripe-rule clips; its "spatial patterns" folder holds flash-area
masks. IRIS ships still images only, and its tests use two (`shapes.png` should pass,
`20stripes.png` should fail). No Harding or EBU pattern test sequence was found (UNVERIFIED). No
Ofcom pattern ruling was found, but the sweep covered only 142 of 526 bulletins (2016 to 2019 in
full, 2020 to 2026 not at all); the rest are candidates when known-failed broadcasts are collected
for the reference set. The only pattern case found is Tekken 8 removing a striped filter before
launch, with no regulator involved.

## 6. "Clearly discernible" and "most of the screen"

| Source | Finding | Status |
|---|---|---|
| Ofcom notes and BT.1702-3 Annex 2 | Harmful patterns "can be expected to be obviously discernible". This is not a threshold | VERIFIED |
| Wilkins 2005 | A difference above 3 cd/m2 is the only stripe-definition number in the literature | VERIFIED |
| JBA guideline (1998, revised 2006 and 2020; [archive copy](https://web.archive.org/web/20250701014517/https://www.j-ba.or.jp/category/broadcasting/jba103852)) | "画面の大部分を占めることも避ける" ("also avoid patterns occupying most of the screen"), with no numbers. NHK 1998 lists "「画面の大部分」の大部分の範囲" (what range "most of the screen" means) as undefined. TV Tokyo 2014 (ITE 38.21) calls 2 to 4 stripes per degree the most dangerous, without giving a threshold | VERIFIED |

## What this adds up to

| Parameter | Best-supported value | Source |
|---|---|---|
| Spatial frequency | Peak about 2 to 3 cpd; core band 1 to 4 cpd; at least 50% of patients at risk from 0.63 to 9.8 cpd; zero risk outside 0.41 to 18.5 cpd | Wilkins 1979; Wilkins 2005 curve |
| Contrast | Rule: 20 cd/m2 difference with the dark bar below 160 cd/m2. Stripe definition: more than 3 cd/m2. Michelson risk rises sharply from 0.2 to 0.4 | Ofcom; Wilkins 2005; Wilkins 1979 |
| Luminance | Ofcom has none; the proposal is a lightest stripe above 50 cd/m2 | Wilkins 2005, Harding 2005 |
| Stripe count | More than 5 pairs (Ofcom). Proposal: 5 if changing, 8 if static, 8 or 12 if drifting | Ofcom; Harding 2005; Wilkins 2005 |
| Area | 25% if changing, 40% if stationary, or 0.006 sr at the minimum viewing distance | Ofcom; Harding 2005 |
| Duration | 0.5 s (proposals, ISO draft, Harding FPA, IRIS); Ofcom itself has none | Wilkins 2005, ISO draft clause 5.3.1, which is 5.3 d) in ISO 9241-391:2016 |
| Motion | Oscillating is most provocative, drifting least; about a 2x risk ratio | Binnie 1985; Wilkins 2005 |
| Orthogonal structure and checkerboards | Lower risk; the rule-type statements are a note to ISO draft clause 5.3.1, note 2 to 5.3 in ISO 9241-391:2016, and the 2004 notes of the Harding FPA's maker, which accept elements on a square grid ([section 3](#3-tools)) | Wilkins 1979, 2005; ISO draft; the maker's notes |

Five parameters have no published value at all:

- Regularity: Harding has a regularity limit but does not publish it.
- Stripe definition beyond 3 cd/m2: nothing more specific exists.
- Duty cycle and waveform: *Visual Stress* gives measurements but no cutoff, and the notes of 2004
  in section 3 set no limit. Each light share
  tested, from 20% to 80%, provoked a response, and sine stripes provoke too (row above).
- Area measurement method: no source says whether to use a bounding box, a mask, or summed stripe
  area.
- Viewing distance for HD screens.

When this research was reported to martinfrancois (19:14 UTC), regularity, the area measurement
method and the viewing distance were named as the open points for step 2 of
[ADR 0015](../adr/0015-four-step-procedure-for-interpretations.md), measurement on the reference set. The viewing
distance then got a stated default with an override ([ADR 0022](../adr/0022-pattern-viewing-distance-default.md)). The
stripe definition and the duty cycle were not discussed with martinfrancois; they are open, and the
change that specifies the pattern rules has to settle them through the same procedure.

The [pattern model](../architecture/pattern-model.md) settled them on 2026-11-14, each with its
decision record: the stripe definition, regularity, the area method, duration, motion and
checkerboards. Duty cycle and waveform have no limit there. Stripes of any duty cycle and any
profile count when they meet the critical difference.
