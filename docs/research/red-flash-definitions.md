# Red flash definitions

Gathered on 2026-11-13, during the design interview, to answer martinfrancois's question of what
other tools do about red flashes under the broadcast standards (Q6 in the [design
interview](../design-interview-2026-11-13.md)). A research run read vendor manuals and data sheets,
QC tool documentation, the UK DPP documents, the ITC and Ofcom texts, all four editions of ITU-R
BT.1702, Japanese broadcaster papers on J-STAGE, the source of open-source tools, the W3C working
group archive and the Trace gap-analysis paper.

How to read the status column: VERIFIED means the page or PDF at the linked address was read and
says what the row reports. UNVERIFIED means the claim rests on an abstract, a search result or a
second-hand quote, or that nothing was found. "Pass the standard's sentence through" means a vendor
repeats the standard's "saturated red" wording and adds no number.

The decision this evidence supports is [ADR 0016](../adr/0016-iso-red-flash-definition-for-broadcast-standards.md).

## Summary

One vendor manual states a red share. The PSE section of Tektronix's Cerify manual, whose analysis
uses the Harding engine that Cerify licenses, defines a saturated red as red exceeding 80% of the
total colour content, and gives no colour-difference threshold (section 2). The maker of the Harding
FPA published its own rule in 2004: a red share of at least 0.8 and a change of at least 20 in (R −
G − B) x 1.6 (section 1, found on 2026-12-23). Its current documents don't repeat it. No other tool
or authority found publishes the red-flash definition it uses for ITU-R BT.1702, Ofcom or the
Japanese guideline. The other public numbers come from the WCAG lineage, plus one TV Tokyo paper for
Japan.

## 1. Harding FPA and Cambridge Research Systems (CRS)

| Source | What it says | Standard | Status |
|---|---|---|---|
| [HD User's Manual 3.6.0](https://web.archive.org/web/20261101001300/https://www.hardingfpa.com/assets/Downloads/HardingFPA-HD-Users-Manual.pdf) (archived copy of 2026-11-01) | "# Valid Analysis Standards / # Ofcom (ITU), Japan NAB 2006" | Ofcom and ITU are one mode | VERIFIED |
| HardingFPA-X manual 4.0. Its address on hardingfpa.com answered HTTP 404 on 2026-12-07, and web.archive.org had no capture of it under hardingfpa.com that day | "number of transitions to or from a saturated red", and for Japan "80% of the image has seen a significant luminance transition of 20 IRE units". No red threshold anywhere. | all modes | VERIFIED on 2026-11-13, when it was online |
| CRS, [explanatory notes](https://web.archive.org/web/20050512043123/http://hardingfpa.co.uk:80/documents/explanatory_notes.pdf) to the ITC and Ofcom guidance, 2004, section 3 on saturated red | A saturated red has R/(R+G+B) ≥ 0.8 in the gamma-corrected signal. The size of a red change is measured as (R − G − B) x 1.6 on a scale of 0 to 200, with negative values set to 0, and counts from 20 on. The factor was fitted to manual analysis. The notes say that the results are close to the independent ratings of Harding and Binnie | ITC and Ofcom, the analyser of 2004 | VERIFIED, read 2026-12-23 |
| [hardingtest.com FAQ](https://www.hardingtest.com/) | Three modes: "Ofcom/ITC", "Japan/NAB 2006 (Japan Only)", "ITU-R BT.1702-3 (Netflix, Amazon Prime, HDR10, HLG & non-UK)" | all three | VERIFIED |
| Hodgetts (CRS), IBC 2014, [doi 10.1049/ib.2014.0021](https://doi.org/10.1049/ib.2014.0021), as cited by [Jordan and Vanderheiden 2024](https://pmc.ncbi.nlm.nih.gov/articles/PMC11872230/) section 6.5.4 | CRS reports R/(R+G+B) ≥ 0.8 as its own definition "in the absence of a specific definition", and its red analysis excludes colours "which may be perceived as orange or purple" | Harding analysis | Quoted second-hand from the 2024 paper. The IBC paper itself (paywalled, HTTP 403) is UNVERIFIED |
| Harding and Harding 2010, [doi 10.1016/j.apergo.2008.08.005](https://doi.org/10.1016/j.apergo.2008.08.005) | No number for a saturated red. The authors saw no significant difference between colours at a similar luminance, call long-wavelength red more provocative, and say that guidelines usually allow no more than three such flashes a second (p. 505 and 506) | n/a | VERIFIED (full text read 2026-12-23) |
| Binnie et al. 2002, [doi 10.5594/J15330](https://doi.org/10.5594/J15330) | The 2001 ITC text it prints counts a transition to or from a saturated red whatever the luminance (p. 327). The paper gives no number for red: earlier studies conflict, and it calls for more work (p. 326) | ITC 2001 | VERIFIED (full text read 2026-12-07) |

The 2024 paper contradicts itself on Harding's red analysis: its text says Harding excludes colours
"which may be perceived as orange or purple", while its Table 5 lists reddish orange and magenta as
qualifying under Harding.

## 2. Commercial QC tools

| Source | What it says | Standard | Status |
|---|---|---|---|
| [Vidcheck patent US10911797B2](https://patents.google.com/patent/US10911797B2/en) | "contrasts in the red area of the colour spectrum are more likely to trigger PSE seizures". No definition. | Ofcom, ITU | VERIFIED |
| [Interra BATON](https://www.interrasystems.com/file-based-qc.php), [Venera](https://www.veneratech.com/automated-file-qc-system-for-photosensitive-epilepsy-pse), [Hybrik](https://docs.hybrik.com/tutorials/analyze_video_pse/), [Telestream Aurora V6.7 manual](https://www.telestream.net/pdfs/user-guides/Aurora-Automated-File-based-Quality-Control-System-User-Manual-V6.7-077111108.pdf) | They pass the standard's sentence through. Venera says "deeply saturated red"; Hybrik says "There are no specific settings". | BT.1702, DPP | VERIFIED |
| [Hitachi FLICKER CHECK](https://www.hitachi-solutions.com/pdf/flickercheck.pdf) | "area of red are displayed". No criterion. | ITU and JBA | VERIFIED |
| [Tektronix Cerify user manual 7.7](https://download.tek.com/manual/Cerify-Automated-Video-Content-Verification-System-User-Manual-V7.7.pdf#page=122), page 110, read 2026-12-03 | Uses the HardingFPA OEM interface library under licence from CRS. A red flash is a luminance flash "to and from a saturated red", which it defines as red "exceeding 80% of the total color content". The manual gives no colour-difference threshold. | Offers "Ofcom 2009 (UK)" and "NAB 2006 (Japan)"; describes the red, flash and pattern failures against the UK limits | VERIFIED |
| Leader, Astrodesign, K-WILL | Nothing found | n/a | UNVERIFIED |

## 3. DPP (UK broadcasters' delivery body)

| Source | What it says | Status |
|---|---|---|
| [DPP PSE Devices v3.4.1](https://clearcast.co.uk/wp-content/uploads/2024/02/DPP-Supplement-PSE-Test-Devices-v3.4.1-1.pdf) | "products that have been agreed by the UK broadcasters to competently perform PSE testing"; "This Supplement is not a DPP document". It lists products and algorithm versions only, with no protocol, red criterion or test material. | VERIFIED |
| [DPP012 v2.0](https://cdn-2.4sales.com/staging/2025-11/dpp012-production-and-post-production-commercial-guidance-v2.0[43].pdf) | Requires "a tool that complies with the ITU-R BT.1702-2 or ITU-R BT.1702-3 recommendation" | VERIFIED |

## 4. Ofcom and ITC

| Source | What it says | Status |
|---|---|---|
| [ITC gn_flash.pdf, July 2001 (archive copy)](https://web.archive.org/web/20210402125242id_/https://www.ofcom.org.uk/__data/assets/pdf_file/0021/16248/gn_flash.pdf) | The same sentence as today's Annex 1. The appendix covers luminance only. | VERIFIED |
| Ofcom Broadcast Bulletins 148, 178, 275, 280, 287 | No red-flash wording | VERIFIED (absence) |
| Any Ofcom number for red | Not found | UNVERIFIED |

## 5. ITU-R

| Source | What it says | Status |
|---|---|---|
| [BT.1702-0](https://www.itu.int/dms_pubrec/itu-r/rec/bt/R-REC-BT.1702-0-200502-I!!PDF-E.pdf) through [BT.1702-3](https://www.itu.int/dms_pubrec/itu-r/rec/bt/R-REC-BT.1702-3-202311-I!!PDF-E.pdf) | Identical red sentence and identical "more explicit definitions… will also be required" wording in all four editions. None cites ISO or WCAG. | VERIFIED |
| Working Party 6C drafts [C-0221](https://www.itu.int/md/R19-WP6C-C-0221/en) and [C-0263](https://www.itu.int/md/R19-WP6C-C-0263/en) | "Restricted to TIES users" | Content UNVERIFIED |

## 6. Japan

| Source | What it says | Status |
|---|---|---|
| [NHK STRL, ITE Tech. Rep. 22(40), 1998](https://www.jstage.jst.go.jp/article/itetr/22.40/0/22.40_1/_pdf/-char/ja) | 「ガイドラインに明確な規定のない項目…「鮮やかな赤」の範囲」 (the range of vivid red is not defined in the guideline). NHK set its own experience-based values, which are not published. Its detector correlates frame differences of 「Cw＝0.63R−0.47G−0.16B」. | VERIFIED |
| [TV Tokyo, ITE Tech. Rep. 38(21), 2014](https://www.jstage.jst.go.jp/article/itetr/38.21/0/38.21_21/_pdf/-char/ja) | 「106°から90°に至る色相で、彩度の高い（50%以上）の色」 (NTSC vectorscope hue 106° to 90°, saturation of 50% or more) | VERIFIED. That this comes from the 民放連 2006 解説資料 (the commercial broadcasters' 2006 explanatory notes) is UNVERIFIED |
| [TV Tokyo, ITE Tech. Rep. 23(7), 1999](https://www.jstage.jst.go.jp/article/itetr/23.7/0/23.7_53/_pdf/-char/ja) | In-house rule: no flicker at 4 Hz or faster over more than 10% of the screen; an FFT runs per channel, 「通常RチャンネルとBチャンネル」 (normally the R and B channels) | VERIFIED |

## 7. Open-source and academic tools

| Tool | Red rule | Status |
|---|---|---|
| [FFmpeg vf_photosensitivity](https://github.com/FFmpeg/FFmpeg/blob/master/libavfilter/vf_photosensitivity.c), [Apple VideoFlashingReduction](https://github.com/apple-aiml-research/VideoFlashingReduction) | None. FFmpeg sums RGB differences; Apple uses luminance only. | VERIFIED |
| [iris-pse-detection](https://github.com/tokoroten/iris-pse-detection/blob/main/src/iris_pse_detection/flash.py), [PEAT_V2](https://github.com/rakeeb-hossain/PEAT_V2/blob/master/rkbcore.cpp) | `red_ratio >= 0.8`, `(r - g - b) * 320` (the WCAG 2.0 formula) | VERIFIED |
| [EA IRIS 1.1.0](https://github.com/electronicarts/IRIS) | The WCAG 2.0 formula, with 0 for a pixel that is no saturated red, compared on the mean of the frame ([existing tools](existing-tools.md#ea-iris)) | VERIFIED |
| [PEAT 1.6](https://trace.umd.edu/peat/) | Its [user guide, section 8](https://trace.umd.edu/photosensitive-epilepsy-analysis-tool-peat-user-guide/), prints the WCAG 2.0 formula as "the current working definition in the field". In the runs below the program does not count every red flash the formula counts | VERIFIED: guide read 2026-12-23, program measured 2026-12-06 |
| Luma (Includia), [paper, "Features of Flashing Content", equations 4 to 7](https://web.archive.org/web/20240218211449/https://www.includia.com/luma-paper.pdf#page=2) | The WCAG 2.0 formula: one state has a share R/(R + G + B) of at least 0.8, and 320 x max(0, R − G − B) changes by more than 20. Table 2 lists three red test videos | VERIFIED, read 2026-12-23 |

No open-source tool found implements the ISO u′v′ rule. EA IRIS's code and Luma's paper use the
WCAG 2.0 formula. So does PEAT_V2, an unofficial reimplementation of PEAT. PEAT's own user guide
prints the formula too, but PEAT 1.6 does not count every red flash that the formula counts.

martinfrancois ran PEAT 1.6 under Wine 11.0 on generated clips on 2026-12-06, as its licence
allows ([comment on issue 432](https://github.com/martinfrancois/seizurecheck/issues/432#issuecomment-7484167779)).
Each clip fills the frame at 30 frames per second for 3 s, three frames of one colour and three of
the other, 5 flashes a second, as uncompressed RGB24 AVI. The two colours of each pair have about
the same relative luminance, so only red can count. The red share is taken on linear values.

| 8-bit sRGB colours | Red share of the red end | Change of (R − G − B) x 320, our arithmetic | PEAT 1.6 | seizurecheck at 22d3b6ab, WCAG |
| --- | --- | --- | --- | --- |
| (255, 0, 0) and (127, 127, 127) | 1.0 | 320 | fails, red on 63 frames | fails, red |
| (235, 25, 25) and (119, 119, 119) | 0.98 | 260 | fails, red on 63 frames | fails, red |
| (225, 30, 30) and (115, 115, 115) | 0.97 | 233 | fails, red on 63 frames | fails, red |
| (200, 40, 40) and (104, 104, 104) | 0.93 | 171 | fails, red on 63 frames | fails, red |
| (173, 64, 64) and (24, 112, 112) | 0.80 | 101 | passes, no red frame | fails, red |

The last pair is the one in the Trace Center's red test videos, such as
`broadcast_30fps_red01/f001f004m`. PEAT found no red on any of the 60 Trace videos of the clip set,
including the four that Trace's lists expect to fail on a red flash alone, which seizurecheck
fails. martinfrancois reads this as PEAT's red test needing a higher red share than the WCAG 2.0
formula, between 0.80 and 0.93 on linear values or between 0.57 and 0.71 on the 8-bit codes. The
last pair also has a cyan where the others have a grey, so the runs do not separate the share from
the other colour.

## 8. Origin of the numbers and why WCAG changed them

| Source | What it says | Status |
|---|---|---|
| [Vanderheiden, WAI working group list, 2007-10-28](https://lists.w3.org/Archives/Public/w3c-wai-gl/2007OctDec/0040.html) | First appearance found of "R/(R+ G + B) >= 0.8, and the change in the value of (R-G-B)x320 is > 20" | VERIFIED |
| CRS, [explanatory notes](https://web.archive.org/web/20050512043123/http://hardingfpa.co.uk:80/documents/explanatory_notes.pdf), 2004 | Older than that message. Its factor of 1.6 on a scale of 0 to 200 matches the factor of 320 on a scale of 0 to 1. The notes count from 20 on, WCAG 2.0 above 20. The notes apply it to the "gamma corrected" signal and don't make clear whether that means encoded or linear values. WCAG uses linear values. On encoded values the two can give different results. The matching factor fits the guess of the Trace paper in this table, that the numbers began with the Harding FPA | VERIFIED, read 2026-12-23. That one came from the other is our inference |
| [WCAG 2.0](https://www.w3.org/TR/WCAG20/) | Cites "[HARDING-BINNIE]", an unpublished 2002 ITC calibration-tape analysis | VERIFIED |
| [WCAG 2.1 of 5 June 2018](https://www.w3.org/TR/2018/REC-WCAG21-20180605/#dfn-general-flash-and-red-flash-thresholds) | The same note as WCAG 2.0: a share of 0.8 or more and a change of more than 20 in (R − G − B) x 320 | VERIFIED, read 2026-12-20 |
| WCAG 2.1 of [21 September 2023](https://www.w3.org/TR/2023/REC-WCAG21-20230921/#dfn-general-flash-and-red-flash-thresholds) and of [6 May 2025](https://www.w3.org/TR/2025/REC-WCAG21-20250506/#dfn-general-flash-and-red-flash-thresholds), and [WCAG 2.2](https://www.w3.org/TR/WCAG22/#dfn-general-flash-and-red-flash-thresholds) | Note 3: a share of 0.8 or more and a distance of more than 0.2 on the CIE 1976 UCS diagram, citing ISO 9241-391. The change log of the 2023 edition of 2.1 does not list the change | VERIFIED, read 2026-12-20 |
| [Jordan and Vanderheiden 2024](https://pmc.ncbi.nlm.nih.gov/articles/PMC11872230/) | The source is "unclear… may have initially been a working definition from the HardingFPA tool". The change was made "to harmonize with… ISO 9241–391", because under the old rule "both states of a red flash could be saturated red (e.g., #FF0000 and #FF3636)". They admit "limited information for picking a color difference threshold", and call the 0.8 share "likely conservative for darker reds". | VERIFIED |
| [w3c/wcag issue 4285](https://github.com/w3c/wcag/issues/4285) | The change "isn't noted in the changelog" | VERIFIED |

## 9. Expert views

| Source | What it says | Status |
|---|---|---|
| [Trace pseGuidelines](https://github.com/traceRERC/pseGuidelines/blob/main/pseGuidelines.md) | Proposes a u′v′ difference of "0.2 units or greater" for BT.709, BT.2020 and BT.2100. It says "≥" where ISO 9241-391 and WCAG 2.2 say "more than 0.2". | VERIFIED |
| [Epilepsy Action](https://www.epilepsy.org.uk/press/photosensitive-epilepsy-and-online-content) | "Avoids fully saturated reds". No number. | VERIFIED |
| EBU | Nothing found | UNVERIFIED |

## 10. Clinical studies of red and colour flicker

Read on 2026-12-07, in full where the row is VERIFIED; an UNVERIFIED row rests on the abstract
alone. They bear on the 0.8 share, the 0.2 distance and a floor,
though none sets a number for them.

| Source | What it says | Status |
|---|---|---|
| Takahashi and Tsukahara 1976, [doi 10.1016/0013-4694(76)90040-7](https://doi.org/10.1016/0013-4694(76)90040-7) | 14 patients chosen because red flicker had provoked them. Flicker of 15 c/s at 20 cd/m2: red provoked all 14; white, yellow, green and blue at the same luminance none (pp. 127 to 128). The red filter passed only light above about 600 nm. Steady blue light of 1.9 cd/m2 added to the red stopped the response in all 14; blue of 1 cd/m2 stopped it in 1 from the start; steady red of 1.9 cd/m2 stopped none. Red flicker of 5 cd/m2 still provoked further patients (p. 134); an earlier study by the same authors found 4 cd/m2 activating (p. 125) | VERIFIED |
| Shirakawa et al. 2001, [doi 10.1046/j.1528-1157.2001.042007922.x](https://doi.org/10.1046/j.1528-1157.2001.042007922.x) | 35 patients, a 21-inch CRT at 1 m. Red/cyan flicker at 3 to 30 Hz provoked a generalized response in 11.4% to 14.0% of stimulations. Red against black provoked 5 of 136; cyan, yellow and magenta against black none (p. 925). | VERIFIED |
| Haigh, Cooper, Wilkins 2018, [doi 10.1016/j.neuropsychologia.2017.11.020](https://doi.org/10.1016/j.neuropsychologia.2017.11.020) | Replots the flicker results of Parra et al. 2007 against u'v' distance: four colour pairs from 0.33 to 0.56 apart, responses rising with distance (p. 4). No pair under 0.33 was tested | VERIFIED |
| Parra, Lopes da Silva, Stroink, Kalitzin 2007, Brain 130(6), [doi 10.1093/brain/awm103](https://doi.org/10.1093/brain/awm103) (free on the publisher's site) | 43 patients sensitive to strobe and black-and-white patterns, 25 of them also to colour. LED field of up to 180 degrees at 30 cm, 10 to 30 Hz, modulation depth 25% to 100%, top level given only as 100 lux. Red was the single colour with the lowest depth threshold. Alternating red and blue described as isoluminant provoked all 25 colour-sensitive patients, blue and green only 7. Alternating colours worked best at 10 to 15 Hz, single colours at 20 to 30 Hz. Mean latency 0.55 s for white, 0.79 s for single colours, 1.44 s for alternating colours. The authors conclude that colour modulation acts apart from luminance. No number for saturation, colour difference or a floor | VERIFIED |
| Takahashi and Tsukahara 1980, Tohoku J Exp Med 130(3), [doi 10.1620/tjem.130.273](https://doi.org/10.1620/tjem.130.273) (free on J-STAGE) | 72 patients chosen because red flicker or flickering patterns had provoked them. 15 Hz flicker at 20 cd/m2 on a screen of about 27 by 40 degrees (our arithmetic from 12 by 18 cm at 25 cm): red provoked 65 (90%), white 9 (13%), steady red none (Table 1, p. 276). Nothing darker than 20 cd/m2 was tested | VERIFIED |
| Takahashi, Tsukahara, Kaneda 1981, Tohoku J Exp Med 133(2), [doi 10.1620/tjem.133.129](https://doi.org/10.1620/tjem.133.129) | Abstract: in 232 people with epilepsy, not chosen for photosensitivity, 15 Hz red flicker at 20 cd/m2 provoked a response in 8.1%, a white strobe in about 1% | UNVERIFIED |
| Binnie et al. 1984, EEG Clin Neurophysiol 58(5), [doi 10.1016/0013-4694(84)90134-2](https://doi.org/10.1016/0013-4694(84)90134-2) | Abstract: 12 patients; flicker that stimulated one kind of cone, below 20 cd/m2, where white flicker had no effect, provoked discharges through the red or the green cones; red was not special | UNVERIFIED |
| Takahashi Y, Fujiwara, Yagi, Seino 1999, Epilepsia 40 suppl. 4, [doi 10.1111/j.1528-1157.1999.tb00902.x](https://doi.org/10.1111/j.1528-1157.1999.tb00902.x) | Abstract: responses that depended on wavelength appeared only with light that contained about 700 nm. Bears on which reds count across display primaries ([ADR 0334](../adr/0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md)) | UNVERIFIED |
| Harding and Fylan 1999, Epilepsia 40(10), [doi 10.1111/j.1528-1157.1999.tb02018.x](https://doi.org/10.1111/j.1528-1157.1999.tb02018.x) | Abstract: responses grow in proportion to contrast, and isoluminant stimuli without colour opponency can provoke them. Nothing on red in the abstract | UNVERIFIED |
| Harding and Jeavons 1994, ISBN 1 898683 02 6, pp. 58 to 61 | 16 patients, coloured flicker matched to white in luminance: red, green and white did not differ for the group and blue was less provocative; 5 patients reacted to a wider range of rates with red. The strong red effect of other studies is tied to deep red filters above about 600 nm | VERIFIED |

## What this adds up to

Vidcheck and Telestream, Interra, Venera, Hybrik and Hitachi all report red flashes against BT.1702,
Ofcom or the Japanese guideline, and none of their documents read states the rule they apply.
Harding's current documents give no red threshold either. Its maker's notes of 2004 do (section 1):
a share of at least 0.8 and a change of at least 20 in (R − G − B) x 1.6. Among the current vendor
documents read, Cerify's manual is the one first-hand statement: a saturated red is red exceeding
80% of the total colour content, and the manual gives no colour-difference threshold. The DPP
certifies product and algorithm versions and has no red criterion or test material. So a
broadcast-standard pass on red rests on the definition each tool applies, and of the current vendor
documents read, only Cerify's states one.

For the Harding engine, Cerify's manual states an 80% share first-hand, where the red failures are
described against the UK limits. Its word "exceeding" excludes a share of exactly 80%. Jordan and
Vanderheiden quote a CRS paper (Hodgetts, IBC 2014) as saying Harding uses R/(R+G+B) ≥ 0.8 "in the
absence of a specific definition", which includes exactly 80%, as the notes of 2004 do. Whether
Harding's current product still uses the rule of 2004, and whether Harding's own product uses the
same share in each of its modes could not be confirmed. Cerify's manual covers its own two modes
only, and the paper is paywalled.

The clinical studies of section 10 support counting red apart from luminance and counting red
against black. They give no direct test of 0.2 or 0.8: the closest colours of the replotted study were 0.33
apart. No study read in full tested red below 4 cd/m2 (Binnie et al. 1984 flickered single cones
below 20 cd/m2 at levels its abstract does not give), so any floor for the red test between that level and
display black is untested.

The nearest thing to a test of the 0.8 share is in Takahashi and Tsukahara 1976: 1.9 cd/m2 of
steady blue added to the 20 cd/m2 red flicker stopped the response in all 14 patients, and 1 cd/m2
stopped it in one patient from the start.
Read with BT.709 luminance weights, the mixture has a red share of about 0.78 with 1.9 cd/m2 of
blue and about 0.87 with 1 cd/m2, which brackets the 0.8 share of ISO 9241-391:2016, Annex E, that the red rule of 5.2.3 uses. Their red filter passed only light above
about 600 nm and their blue is not described as a BT.709 primary, so this is our arithmetic under
an assumption the paper does not support, and neither confirms nor contradicts 0.8.

In Japan, NHK says in print that the guideline leaves vivid red undefined and that it uses its own
unpublished values. TV Tokyo published a vectorscope definition (hue 106° to 90°, saturation of 50%
or more). That is one broadcaster's rule for analogue NTSC signals, not the guideline, and it says
which colours count as red without saying how large a change makes a flash.

There is no authoritative statement for the three broadcast standards. BT.1702 itself says the
definition is still needed. The closest thing to a recommendation is Trace's, which applies the ISO
u′v′ difference to television content, and that is a research proposal. Trace's 48 broadcast red
test videos (18 simple, 30 multi-colour) expect the ISO definition for ITU-R and Ofcom. Trace has no
red test videos for the Japanese guideline and notes that many of its failing red flashes "would
pass" it, so Trace reads the Japanese guideline as having no red test.
