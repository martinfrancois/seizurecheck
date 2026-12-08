# Sources

Every standard, paper, manual and repository the design of seizurecheck rests on, gathered between
2026-11-13 17:13 and 19:24 UTC during the design interview and its research runs. Each entry gives
where to get it, the edition or date read, and what it was used for. Rows added later give the
date they were read. Pages that could not be read
are marked. The research notes cite these sources row by row with VERIFIED and UNVERIFIED marks.

## Texts that are not freely available

- **ISO 9241-391:2016**, Ergonomics of human-system interaction, Part 391: Requirements, analysis
  and compliance test methods for the reduction of photosensitive seizures. Sold by ISO ([catalogue
  page](https://www.iso.org/standard/56350.html)); the catalogue page, the online preview and a
  reseller sample all refused automated access (HTTP 403 or 404). The published text, first edition
  of 1 February 2016, was read in full on 2026-12-07, and the ISO rule set follows it
  ([ADR 0351](../adr/0351-the-iso-rule-set-follows-the-published-2016-text.md), [ISO
  digest](../standards/iso-9241-391-2016.md)). The rule set was first built from the German draft
  **E DIN EN ISO 9241-391:2014-04** (= ISO/DIS 9241-391:2014, 21 pages), which martinfrancois holds
  and may not share, plus public summaries of the standard (the Trace paper, WCAG 2.2's note). Every
  number in the draft that the rule set uses is the same in the 2016 text. Neither text is committed
  or quoted in this repository; the docs restate their rules in their own words and cite clause
  numbers only. A second edition is in preparation.
- **Harding FPA manuals and data sheets** were free downloads from hardingfpa.com (listed below),
  but the Harding analysis itself is proprietary and unpublished. On 2026-12-07 their
  addresses answered HTTP 404. The list links a web.archive.org copy where one was found.
- **Hodgetts, IBC 2014** ([doi 10.1049/ib.2014.0021](https://doi.org/10.1049/ib.2014.0021)) is
  paywalled; it is cited only second-hand, through the Trace paper.
- **Wilkins, *Visual Stress* (1995, ISBN 0 19 852174 X)** and **Harding and Jeavons,
  *Photosensitive Epilepsy* (1994, ISBN 1 898683 02 6)** are books that are not free to read. Their
  chapters on flicker, patterns and television were read on 2026-12-07; the docs cite them by
  printed page.

No standards PDF, and no text extract of one, is committed to this repository
([ADR 0011](../adr/0011-standards-texts-stay-out-of-the-repository.md)).

## Standards and guidelines

| Source | Edition read | Where to get it | Used for |
| --- | --- | --- | --- |
| ITU-R BT.1702-3, Guidance for the reduction of photosensitive epileptic seizures caused by television | 11/2023 | [PDF](https://www.itu.int/dms_pubrec/itu-r/rec/bt/R-REC-BT.1702-3-202311-I!!PDF-E.pdf), [edition list](https://www.itu.int/rec/R-REC-BT.1702/en) | ITU-R rule set, HDR rule, luminance table, Annex 3 processing sketch; [digest](../standards/itu-r-bt-1702-3.md) |
| ITU-R BT.1702-0, -1, -2 | 02/2005, 07/2018, 10/2019 | [-0 PDF](https://www.itu.int/dms_pubrec/itu-r/rec/bt/R-REC-BT.1702-0-200502-I!!PDF-E.pdf), [-1 DOCX](https://www.itu.int/dms_pubrec/itu-r/rec/bt/R-REC-BT.1702-1-201807-S!!MSW-E.docx), [-2 PDF](https://www.itu.int/dms_pubrec/itu-r/rec/bt/R-REC-BT.1702-2-201910-I!!PDF-E.pdf) | Edition history; the red sentence in all four editions; -2 is the basis of the 2020 Japanese text and is accepted by the DPP; Appendix 1 of -0 gives the pacing allowance as nine frames at 50 Hz and ten frames at 60 Hz ([broadcast evidence](trace-broadcast-evidence.md#the-nine-frames-of-ofcom)) |
| ITU-R BT.500-15 | 05/2023 | [PDF](https://www.itu.int/dms_pubrec/itu-r/rec/bt/R-REC-BT.500-15-202305-I!!PDF-E.pdf) | Design viewing distance 3.2H for 1920 x 1080 (pattern default) |
| ITU-R BT.709, BT.1886, BT.2020, BT.2100 | current | [BT.709](https://www.itu.int/rec/R-REC-BT.709), [BT.1886](https://www.itu.int/rec/R-REC-BT.1886), [BT.2020](https://www.itu.int/rec/R-REC-BT.2020), [BT.2100](https://www.itu.int/rec/R-REC-BT.2100) | Colour and transfer functions for decoding |
| Ofcom Broadcast Code guidance notes, Section 2, Annex 1 (Guidance Note on Flashing Images and Regular Patterns in Television) | Issue Twelve, 18 July 2017; Annex 1 text from ITC July 2001, editorial amendment June 2002, re-issued by Ofcom 25 July 2005 | [PDF](https://www.ofcom.org.uk/siteassets/resources/documents/tv-radio-and-on-demand/broadcast-guidance/programme-guidance/broadcast-code-guidance/section-2-guidance-notes.pdf) (Ofcom's site blocked automated download; martinfrancois supplied a copy) | Ofcom rule set; [digest](../standards/ofcom-annex-1-2017.md) |
| ITC Guidance Note on flashing images (`gn_flash.pdf`) | July 2001 | [archive copy](https://web.archive.org/web/20210402125242id_/https://www.ofcom.org.uk/__data/assets/pdf_file/0021/16248/gn_flash.pdf) | Text history; no red number |
| Ofcom Broadcasting Code, Section 2 | current | [PDF](https://www.ofcom.org.uk/__data/assets/pdf_file/0020/132077/Broadcast-Code-Section-2.pdf) | Rule 2.12 |
| WCAG 2.2, Success Criterion 2.3.1, and its Understanding page | WCAG 2.2 (W3C Recommendation); Understanding page read 2026-11-13 | [WCAG 2.2](https://www.w3.org/TR/WCAG22/#three-flashes-or-below-threshold), [Understanding 2.3.1](https://www.w3.org/WAI/WCAG22/Understanding/three-flashes-or-below-threshold.html) | WCAG rule set, 341 x 256 area, HDR fallback, red definition; [digest](../standards/wcag-2-3-1.md) |
| WCAG 2.0 | 2008 | [W3C](https://www.w3.org/TR/WCAG20/) | The old red formula |
| CSS Values and Units Level 3 | current | [W3C](https://www.w3.org/TR/css-values-3/) | The CSS reference pixel (0.0213°) |
| アニメーション等の映像手法に関するガイドライン (NHK and JBA guideline on animation and similar visual techniques) | created 1998-04-08, revised 2006-04-01 and 2020-04-01 | [live page](https://j-ba.or.jp/stance/jba103852.html); [April 2025 archive](https://web.archive.org/web/20250403040424/https://j-ba.or.jp/category/broadcasting/jba103852) | NHK/JBA rule set; [digest](../standards/nhk-jba-2020.md) |
| NHK/JBA guideline, 2006 text | 2006-04-01 | [cable operator's programme standard](https://www.tcnet.ne.jp/wp-content/uploads/community_ch/broadcasting-plan-standard/standard_Exhibit.pdf) | The pre-HDR text Harding's "Japan NAB 2006" mode follows |
| Trace proposed PSE guidelines | 2024 (repository created 2024-12-17, commit 48d0c20) | [pseGuidelines](https://github.com/traceRERC/pseGuidelines): `pseGuidelines.md` (CC BY 4.0), `guidelinesFromPaper.md` (CC BY-ND 4.0) | Trace 2024 rule set; [digest](../standards/trace-2024-proposal.md) |
| ISO 9241-391 | see above | see above | ISO rule set; [digest](../standards/iso-9241-391-2016.md) |

## UK delivery rules

| Source | Edition | Where | Used for |
| --- | --- | --- | --- |
| DPP Supplement: PSE test devices | v3.4.1 | [PDF](https://clearcast.co.uk/wp-content/uploads/2024/02/DPP-Supplement-PSE-Test-Devices-v3.4.1-1.pdf) | Harding's status; the list has no protocol or test material |
| DPP012 production and post-production commercial guidance | v2.0 | [PDF](https://cdn-2.4sales.com/staging/2025-11/dpp012-production-and-post-production-commercial-guidance-v2.0[43].pdf) | Accepts a tool following BT.1702-2 or BT.1702-3; certificate rationale |
| ASA guidance on flashing images, a Citroën ruling, an outdoor-advertising policy, broadcaster help pages | read 2026-11-13 | [ASA guidance](https://www.asa.org.uk/news/flashing-images-in-advertising.html), [ASA ruling](https://www.asa.org.uk/rulings/citroen-uk-ltd-a11-164759.html), [Outsmart policy](https://outsmart.org.uk/site/userfiles/File/20240702173357_Photosensitivity_and_Flashing_Images_Policy.pdf) | Search for any published red-flash number (none) |
| Ofcom Broadcast Bulletins | 142 of 526 scanned (2016 to 2019 in full) | [Ofcom](https://ofcom.org.uk/tv-radio-and-on-demand/broadcast-standards/section-two-harm-offence) | No pattern ruling found; candidates for known-failed broadcasts |

## Law naming WCAG versions (context for the editions decision)

| Source | Used for |
| --- | --- |
| [WCAG version requirements by rule](https://www.adacompliancepros.com/blog/wcag-version-requirements-by-rule) | Which law names which WCAG version |
| [ADA Title II WCAG 2.1 AA requirement](https://itsupport.bellevuewa.gov/support/solutions/articles/23000154827) | The 2024 US rule for state and local government points to WCAG 2.1 |
| [Section 508 overview](https://a11ybot.pages.dev/learn/section-508/) | Section 508 points to WCAG 2.0 |
| [EN 301 549 overview](https://maxaccess.io/en-301-549) | EN 301 549 points to WCAG 2.1, with a move to 2.2 under way |
| [The standards landscape](https://wcag22aa-org.pages.dev/is-wcag-2-2-required/standards-landscape/) | Same question |
| [w3c/wcag issue 4285](https://github.com/w3c/wcag/issues/4285) | The red-definition change is not in the WCAG changelog |
| [WAI working group email, 2007-10-28](https://lists.w3.org/Archives/Public/w3c-wai-gl/2007OctDec/0040.html) | First appearance of the 0.8 red share |

These are secondary pages, used only for Q20 context.

## Japanese papers and documents

| Source | Used for |
| --- | --- |
| [NHK STRL, ITE Tech. Rep. 22(40), 1998](https://www.jstage.jst.go.jp/article/itetr/22.40/0/22.40_1/_pdf/-char/ja) | Vivid red and "most of the screen" are undefined; NHK's in-house values; NHK pattern detector |
| [TV Tokyo, ITE Tech. Rep. 38(21), 2014](https://www.jstage.jst.go.jp/article/itetr/38.21/0/38.21_21/_pdf/-char/ja) | TV Tokyo's red definition (the rejected option for NHK/JBA); 2 to 4 stripes per degree most dangerous |
| [TV Tokyo, ITE Tech. Rep. 23(7), 1999](https://www.jstage.jst.go.jp/article/itetr/23.7/0/23.7_53/_pdf/-char/ja) | TV Tokyo's in-house flicker rule |
| [JBA broadcast standards page](https://j-ba.or.jp/stance/jba101010.html), [iTSCOM programme standard](https://www.itscom.co.jp/corporate/info/bcstd.html), other broadcasters' programme standards | Currency check: they still cite the 2020 revision |
| [NHK engineering article, 2020](https://www.nhk-fdn.or.jp/es/view/pdf/VIEW2020_39_6_11.pdf) | Background to the HDR reading |
| [Morita (NHK STRL), JEITA flat-panel display symposium slides, 2007](https://home.jeita.or.jp/device/lirec/symposium/lcd_2007/doc/4C_morita070309.pdf), with the [ministry's summary of the same project](https://www.soumu.go.jp/menu_seisaku/ictseisaku/ictR-D/nw_human_int/pdf/nhi_seitaieikyou_2-3.pdf) | The two detectors it names, Harding FPA and NHK's reference instrument, assumed white at 200 cd/m2 and gamma 2.2; the project read the quarter-screen area as the visual angle of a quarter of a 25-inch screen at 2 m and scaled it to the real screen and distance; response grows with area up to 48 degrees (read 2026-12-07) |

## Science

| Source | Used for |
| --- | --- |
| Wilkins, Darby, Binnie 1979, Brain 102:1 ([doi 10.1093/brain/102.1.1](https://doi.org/10.1093/brain/102.1.1), [PubMed 106922](https://pubmed.ncbi.nlm.nih.gov/106922)) | Spatial frequency, contrast, isoluminant red/green, orientation, pattern size and the share of visual cortex (full text, read 2026-12-07) |
| Binnie, Findlay, Wilkins 1985 ([doi 10.1016/0013-4694(85)91065-x](https://doi.org/10.1016/0013-4694(85)91065-x), [PubMed 2408857](https://pubmed.ncbi.nlm.nih.gov/2408857)) | Oscillating, phase-reversing and drifting gratings, with the probability per patient (full text, read 2026-12-07) |
| Wilkins, Emmett, Harding 2005, Epilepsia 46(8) ([DOI](https://doi.org/10.1111/j.1528-1167.2005.01405.x)) | Pattern risk curve, area, luminance, duration, motion (full text) |
| Harding et al. 2005 consensus guidelines ([DOI](https://doi.org/10.1111/j.1528-1167.2005.31305.x)) | Consensus flash and pattern wording; 0.006 sr |
| Fisher et al. 2005 review ([DOI](https://doi.org/10.1111/j.1528-1167.2005.31405.x)) | Frequency range 1 to 65 Hz; pattern facts |
| Fisher et al. 2022 ([DOI](https://doi.org/10.1111/epi.17175), [Essex repository](https://repository.essex.ac.uk/34275/)) | Frequency range 3 to 60 Hz; a misattribution of the Wilkins proposal to UK and Japanese rules |
| Penacchio and Wilkins 2015 (St Andrews repository copy) | Visual discomfort model (discomfort, not seizures) |
| Binnie et al. 2002, SMPTE Journal 111(6-7) ([doi 10.5594/J15330](https://doi.org/10.5594/J15330)) | Risk model behind the 2001 ITC rules: frequency, modulation, luminance and area; the 2001 rule text with its overscan note (full text, read 2026-12-07) |
| Takahashi, Tsukahara 1976, EEG Clin Neurophysiol 41(2) ([doi 10.1016/0013-4694(76)90040-7](https://doi.org/10.1016/0013-4694(76)90040-7)) | Red flicker against other colours, blue light that stops the response, latencies (full text, read 2026-12-07) |
| Shirakawa et al. 2001, Epilepsia 42(7) ([doi 10.1046/j.1528-1157.2001.042007922.x](https://doi.org/10.1046/j.1528-1157.2001.042007922.x)) | Red/cyan and red/black flicker on a CRT (full text, read 2026-12-07) |
| Haigh, Cooper, Wilkins 2018, Neuropsychologia 108 ([doi 10.1016/j.neuropsychologia.2017.11.020](https://doi.org/10.1016/j.neuropsychologia.2017.11.020)) | Parra et al. 2007 replotted against u'v' separation (full text, read 2026-12-07) |
| Parra et al. 2007, Brain 130(6) ([doi 10.1093/brain/awm103](https://doi.org/10.1093/brain/awm103)) | Colour modulation apart from luminance, isoluminant colour pairs, latencies; cited by ISO 9241-391:2016 (full text, free, read 2026-12-07) |
| Takahashi, Tsukahara 1980, Tohoku J Exp Med 130(3) ([doi 10.1620/tjem.130.273](https://doi.org/10.1620/tjem.130.273)) | Red flicker against white flicker at 20 cd/m2 in 72 patients (full text, free, read 2026-12-07) |
| Takahashi, Tsukahara, Kaneda 1981, Tohoku J Exp Med 133(2) ([doi 10.1620/tjem.133.129](https://doi.org/10.1620/tjem.133.129)) | Red flicker in 232 people with epilepsy (abstract only) |
| Binnie et al. 1984, EEG Clin Neurophysiol 58(5) ([doi 10.1016/0013-4694(84)90134-2](https://doi.org/10.1016/0013-4694(84)90134-2)) | Cone-isolating flicker below 20 cd/m2 (abstract only) |
| Takahashi Y et al. 1999, Epilepsia 40 suppl. 4 ([doi 10.1111/j.1528-1157.1999.tb00902.x](https://doi.org/10.1111/j.1528-1157.1999.tb00902.x)) | Which wavelengths count as red; cited by ISO 9241-391:2016 (abstract only, not free) |
| Harding, Fylan 1999, Epilepsia 40(10) ([doi 10.1111/j.1528-1157.1999.tb02018.x](https://doi.org/10.1111/j.1528-1157.1999.tb02018.x)) | Contrast and two mechanisms of photosensitivity; cited by ISO 9241-391:2016 for screen luminance and room light (abstract only, not free) |
| Harding, Jeavons 1994, *Photosensitive Epilepsy* (ISBN 1 898683 02 6) | Response by flash rate in 170 patients, television viewing, colour with matched luminance (chapters 2 to 5 and 8) |
| Wilkins 1995, *Visual Stress* (ISBN 0 19 852174 X) | Duty cycle, profile, contrast, luminance, size and motion of patterns (chapters 2 and 7) |
| [Epilepsy Action on online content](https://www.epilepsy.org.uk/press/photosensitive-epilepsy-and-online-content) | "Avoids fully saturated reds", no number |

ISO 9241-391:2016 also cites four works that no doc uses, each judged from its abstract or
catalogue record on 2026-12-07: Kasteleijn-Nolst Trenité et al. 1999, Epilepsia 40 suppl. 4
([doi 10.1111/j.1528-1157.1999.tb00911.x](https://doi.org/10.1111/j.1528-1157.1999.tb00911.x)), a
clinical photic stimulation method; Verrotti et al. 2005, Eur J Neurol 12(11)
([doi 10.1111/j.1468-1331.2005.01085.x](https://doi.org/10.1111/j.1468-1331.2005.01085.x)), a
clinical review; Takahashi Y and Fujiwara 2004, Neurology 62(6)
([doi 10.1212/01.wnl.0000115391.40539.8b](https://doi.org/10.1212/01.wnl.0000115391.40539.8b)), a
survey that judges the Japanese guidelines effective, with no stimulus numbers; and Wilkins and
Lindsay 1985, a chapter in *Recent Advances in Epilepsy 2* (ISBN 0 443 03006 5) on text as a
pattern for the most sensitive people, which would matter if note 2 to 5.3 ever needed a number.

## Trace Center papers

| Source | Used for |
| --- | --- |
| Jordan and Vanderheiden 2024, "International Guidelines for Photosensitive Epilepsy: Gap Analysis and Recommendations", ACM TACCESS 17 ([DOI](https://doi.org/10.1145/3694790); read as the [author manuscript](https://pmc.ncbi.nlm.nih.gov/articles/PMC11872230/) because ACM refused automated access; figures not read, only captions) | Gap analysis, origin of the red numbers, ISO summary, eight internal inconsistencies (see below) |
| Jordan 2025, "Evaluating Conformance of Video Safety Tools for Photosensitive Epilepsy", HCII ([DOI](https://doi.org/10.1007/978-3-031-93848-1_7), [PMC](https://pmc.ncbi.nlm.nih.gov/articles/PMC12249941/)) | How the test videos are built; it scores no tool |

The 2024 paper contradicts itself in eight places: the ITU pacing exception (334 ms against 360 ms);
"more than 20" against "≥ 20" cd/m2; BT.1702-2 against BT.1702-3; the Japanese scene-change limit
(1.5 per second against 3 per second); linear values against "after gamma correction"; Harding
excluding orange and purple in the text while Table 5 lists reddish orange and magenta as
qualifying; the 160 cd/m2 boundary; and an Appendix coefficient of 0.21. Rule logic in seizurecheck
therefore comes from the primary texts and the test definitions, never from the paper's tables.

## Tools: manuals, pages and source code

| Source | Edition or date | Used for |
| --- | --- | --- |
| [Harding FPA site](https://www.hardingfpa.com/), [hardingtest.com](https://www.hardingtest.com/) | read 2026-11-13 | Products, DPP status, modes, HDR options |
| [Harding FPA HD User's Manual](https://web.archive.org/web/20261101001300/https://www.hardingfpa.com/assets/Downloads/HardingFPA-HD-Users-Manual.pdf) | 3.6.0, archived copy of 2026-11-01 (a 3.0.0 copy was also read; it is not online at a stable address) | Analysis modes, pattern detector, masks |
| HardingFPA-X User's Manual: no capture on web.archive.org under hardingfpa.com (checked 2026-12-07) | 4.0, read 2026-11-13 | Scene changes, frame rates, warnings |
| HardingFPA Viewer User's Manual: no capture on web.archive.org under hardingfpa.com (checked 2026-12-07) | 3.10.0, read 2026-11-13 | Report format |
| [Harding analysis algorithms data sheet](https://web.archive.org/web/20240810221633/https://www.hardingfpa.com/assets/Downloads/WEB%20Harding%20Data%20Sheets_Analysis%20Algorithms.pdf) | V3.4, archived copy of 2024-08-10 | "robust to motion" claim |
| [Harding FAQ: how to interpret results](https://www.hardingfpa.com/technical-support/how-to-interpret-hardingfpa-results/) | read 2026-11-13 | Pixel-level transitions, extended flash |
| [Tektronix Cerify user manual](https://download.tek.com/manual/Cerify-Automated-Video-Content-Verification-System-User-Manual-V7.7.pdf#page=122) | 7.7, read 2026-12-03 | Red share stated for the Harding engine it licenses, line crop for VITC |
| [PEAT page](https://trace.umd.edu/peat/), [PEAT user guide](https://trace.umd.edu/?p=719) | PEAT 1.6 (2017-02-15) | PEAT limits, extended-flash warning, "breaking in slow motion" |
| [Trace open-source tool page](https://trace.umd.edu/open-source-photosensitive-epilepsy-analysis-tool/) | read 2026-11-13 | Trace project goals, lead, funding, users |
| [traceRERC/pse-test-media](https://github.com/traceRERC/pse-test-media) | commit ef78542 (2026-09-09), BSD-3-Clause | Test video generator and expected results |
| [electronicarts/IRIS](https://github.com/electronicarts/IRIS) | 1.1.0 (2024-04-21), last push 2025-01-14 | Source-level comparison |
| [apple-aiml-research/VideoFlashingReduction](https://github.com/apple-aiml-research/VideoFlashingReduction) | v1.0, last push 2026-09-11 | Frame-average method, rate snapping |
| [FFmpeg `vf_photosensitivity.c`](https://github.com/FFmpeg/FFmpeg/blob/master/libavfilter/vf_photosensitivity.c) | master, 2026-11-13 | 8 x 8 grid method |
| Luma paper, Topaloglu 2022 ([archive](https://web.archive.org/web/20240218211449/https://www.includia.com/luma-paper.pdf)), [Luma product page](https://web.archive.org/web/20250901145459/https://www.includia.com/luma/) | 2022; page archived 2025-09-01 | Per-pixel method, W/3 x H/3 window, conformance claims |
| [rakeeb-hossain/PEAT_V2](https://github.com/rakeeb-hossain/PEAT_V2), [tokoroten/iris-pse-detection](https://github.com/tokoroten/iris-pse-detection), [gbaloch/pulse](https://github.com/gbaloch/pulse) | read 2026-11-13 | Red formula and pattern checks in small open-source tools |
| [Vidcheck patent US10911797B2](https://patents.google.com/patent/US10911797B2/en) | granted patent | Grid averaging, no motion handling |
| [Interra BATON](https://www.interrasystems.com/file-based-qc.php), [Venera](https://www.veneratech.com/automated-file-qc-system-for-photosensitive-epilepsy-pse), [Hybrik](https://docs.hybrik.com/tutorials/analyze_video_pse/), [Telestream Aurora V6.7 manual](https://www.telestream.net/pdfs/user-guides/Aurora-Automated-File-based-Quality-Control-System-User-Manual-V6.7-077111108.pdf), [Hitachi Flicker Check](https://www.hitachi-solutions.com/pdf/flickercheck.pdf) | read 2026-11-13 | The documents read state no red or measurement rule |

## Language, decoding and build

| Source | Used for |
| --- | --- |
| [zmwangx/rust-ffmpeg (`ffmpeg-next`)](https://github.com/zmwangx/rust-ffmpeg), [crates.io entry](https://crates.io/crates/ffmpeg-next) | Chosen binding; v9.1.0 (2026-11-11), maintenance status |
| [shssoichiro/ffmpeg-the-third](https://github.com/shssoichiro/ffmpeg-the-third) | Fallback binding |
| [larksuite/rsmpeg](https://github.com/larksuite/rsmpeg), [memorysafety/rav1d](https://github.com/memorysafety/rav1d) | Alternatives that fail the 12-month release rule |
| [`libm` crate](https://crates.io/crates/libm) | Deterministic maths |
| [FFmpeg legal page](https://ffmpeg.org/legal.html), [FFmpeg LICENSE.md](https://github.com/FFmpeg/FFmpeg/blob/master/LICENSE.md) | LGPL obligations, GPL parts |
| FFmpeg [ffmpeg.texi](https://github.com/FFmpeg/FFmpeg/blob/master/doc/ffmpeg.texi), [ffprobe.xsd](https://github.com/FFmpeg/FFmpeg/blob/master/doc/ffprobe.xsd), [scaler.texi](https://github.com/FFmpeg/FFmpeg/blob/master/doc/scaler.texi), [raw_pix_fmt_tags.h](https://github.com/FFmpeg/FFmpeg/blob/master/libavcodec/raw_pix_fmt_tags.h), [vf_showinfo.c](https://github.com/FFmpeg/FFmpeg/blob/master/libavfilter/vf_showinfo.c) | The pipe alternative, timestamps, colour tags, bit-exact scaling |
| [asticode/go-astiav](https://github.com/asticode/go-astiav), [GoReleaser cgo limits](https://github.com/goreleaser/goreleaser/blob/main/www/content/resources/limitations/cgo.md), [Go specification](https://go.dev/ref/spec) | Go option |
| [PyAV-Org/pyav-ffmpeg](https://github.com/PyAV-Org/pyav-ffmpeg), [PySceneDetect](https://github.com/Breakthrough/PySceneDetect) | Python option |
| [JEP 306](https://openjdk.org/jeps/306), [Java `Math` javadoc](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/lang/Math.html), [GraalVM FFM](https://www.graalvm.org/latest/reference-manual/native-image/native-code-interoperability/ffm-api/) | Java option |
| [GCC optimize options](https://gcc.gnu.org/onlinedocs/gcc/Optimize-Options.html), [Clang users manual](https://clang.llvm.org/docs/UsersManual.html), [Renovate managers](https://github.com/renovatebot/renovate/tree/main/lib/modules/manager) | C++ option |
| [WebCodecs](https://www.w3.org/TR/webcodecs/) | Browser route |
| [auto-editor](https://github.com/WyattBlue/auto-editor), [Gyroflow](https://github.com/gyroflow/gyroflow), [Rerun](https://github.com/rerun-io/rerun) | Projects that ship FFmpeg |

## Specification workflow

| Source | Used for |
| --- | --- |
| [Fission-AI/OpenSpec](https://github.com/Fission-AI/OpenSpec), [npm package](https://www.npmjs.com/package/@fission-ai/openspec), [openspec.dev docs](https://openspec.dev/) | OpenSpec 2.0.0 (released 2026-11-11): AGENTS.md behaviour, schema fork |
| [intent-driven-dev/intent-driven-template](https://github.com/intent-driven-dev/intent-driven-template), [intent-driven-dev/openspec-schemas](https://github.com/intent-driven-dev/openspec-schemas) | The template martinfrancois asked about; the `adr` step idea |
| [MADR](https://adr.github.io/madr/) | Decision record format |
