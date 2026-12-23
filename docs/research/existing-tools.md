# Existing tools

Gathered on 2026-11-13, at the start of and during the design interview. martinfrancois's opening
message listed the starting material (Luma, Trace's PEAT and open-source tool pages, EA IRIS,
Harding FPA, Trace's GitHub account). Facts come from the tools' own web pages, manuals, data sheets
and source code, the GitHub API (`gh api`) for repository metadata, and the later research runs on
red flashes, measurement details, patterns and languages. Where a fact comes from a summary, a
search result or another paper, the text says so.

This note explains why seizurecheck exists and what it must do better. The detailed evidence on how each
tool measures red flashes, transitions, area, motion and patterns is in [red flash
definitions](red-flash-definitions.md), [flash measurement details](flash-measurement-details.md)
and [pattern hazards](pattern-hazards.md).

## Harding FPA

Commercial analyser by Cambridge Research Systems (CRS) with Whitedot, sold "since 2001"
([hardingfpa.com](https://www.hardingfpa.com/)). Its
[Desktop page](https://www.hardingfpa.com/hardingfpa-for-broadcast/broadcast-industry/hardingfpa-desktop/)
names "Version 7"; in January 2026 the same page named product version 6 with the analysis algorithm
FPA v3.5, v2.5 for SD tape
(["Technical Features" under Overview, archived](https://web.archive.org/web/20260113024325/https://www.hardingfpa.com/hardingfpa-for-broadcast/broadcast-industry/hardingfpa-desktop/)).

- Status in the UK: its
  [Desktop page of January 2026](https://web.archive.org/web/20260113024325/https://www.hardingfpa.com/hardingfpa-for-broadcast/broadcast-industry/hardingfpa-desktop/)
  called it "an allowable PSE device according to DPP Technical Standards v4.0 and later". The UK
  broadcasters' delivery body granted that status; Harding could not declare it for itself. The
  [DPP device list v3.4.1](https://clearcast.co.uk/wp-content/uploads/2024/02/DPP-Supplement-PSE-Test-Devices-v3.4.1-1.pdf)
  lists products and algorithm versions only, with no test protocol or test material.
  [DPP012 v2.0](https://cdn-2.4sales.com/staging/2025-11/dpp012-production-and-post-production-commercial-guidance-v2.0[43].pdf#page=4)
  asks for a certificate "to prevent multiple tests with different results".
- Output: PDF pass certificates and heat maps.
- Formats: base support is 1080p60 SDR; UHD, 8K and HDR (HLG, PQ, Dolby Vision) are paid extensions.
  Runs on Windows 10 and 11 and on macOS. Products: Desktop, Server, UK Digital, an FX plug-in, and
  a Viewer. A separate "legaliser" product changes footage to pass.
- Modes, per [hardingtest.com's FAQ](https://www.hardingtest.com/#headingEight): "Ofcom/ITC",
  "Japan/NAB 2006 (Japan Only)" and "ITU-R BT.1702-3 (Netflix, Amazon Prime, HDR10, HLG & non-UK)".
  The HD manual 3.6.0 treats Ofcom and ITU as one mode. "Japan NAB 2006" is the 2006 Japanese text,
  without the 2020 HDR rules. Neither Harding page says what NAB stands for. NAB, the National
  Association of Commercial Broadcasters in Japan, is the former English name of the JBA, which
  publishes the guideline with NHK ([ABU member page,
  archived](https://web.archive.org/web/20240527221510/https://www.abu.org.my/portfolio-item/the-japan-commercial-broadcasters-association/)).
  The README's comparison keeps the name their page uses, "Japan (NAB)", and a footnote says that
  it is the 2006 edition of the NHK/JBA guideline (checked 2026-12-18).
- Method, from its manuals and FAQ: per-pixel transitions of at least 20 cd/m2 "after compensation
  for motion and noise", then a search for the opposing transition; a per-pixel count of transitions
  in the most recent second; the verdict looks at "the most active 25% of the image frame"; all
  video is resized and analysed in 16:9; a Japan-mode scene change is 80% of the image with a 20 IRE
  transition, which lowers the allowed transitions from 6 to 3; an "extended failure" when
  luminance or red flashing stays at its warning level in at least 80% of the most recent 5 s, which
  its results list beside the other failures ([HD manual 3.6.0, pages 85 and
  86](https://web.archive.org/web/20261101001300/https://www.hardingfpa.com/assets/Downloads/HardingFPA-HD-Users-Manual.pdf#page=86)); a pattern detector for stationary,
  regular patterns with an unpublished regularity limit.
- What its maker published in 2004 ([explanatory
  notes](https://web.archive.org/web/20050512043123/http://hardingfpa.co.uk:80/documents/explanatory_notes.pdf))
  and no current Harding FPA document found repeats: a saturated red has a red share of at least
  0.8, a red change counts from 20 on in (R − G − B) x 1.6 on a scale of 0 to 200, a transition
  needs a step of at least 6 cd/m2 between two frames, motion of up to 1/8 of the screen per frame
  is compensated, and stripes count at 0.5 to 6 cycles per degree ([red flash
  definitions](red-flash-definitions.md#1-harding-fpa-and-cambridge-research-systems-crs), [flash
  measurement details](flash-measurement-details.md), [pattern
  hazards](pattern-hazards.md#3-tools)).
- What it does not publish: the red definition of the current version, how it finds motion, its
  accumulation rule, its luminance mapping apart from the gamma of 2.2 that the 2004 notes assume,
  and its current warning thresholds in physical units. A
  licensee's manual gives a red share. The [Cerify user manual
  7.7](https://download.tek.com/manual/Cerify-Automated-Video-Content-Verification-System-User-Manual-V7.7.pdf#page=122)
  (page 110, read 2026-12-03), whose PSE analysis uses the HardingFPA OEM interface library that
  Cerify licenses from CRS, defines a saturated red as red exceeding 80% of the total colour
  content, and gives no colour-difference threshold. A CRS paper, quoted second-hand, gives
  R/(R+G+B) ≥ 0.8 ([red flash definitions](red-flash-definitions.md)). The
  [Trace paper](https://pmc.ncbi.nlm.nih.gov/articles/PMC11872230/#S33) reports Harding raising an
  extended failure when flashing is "close to the guideline limit … in more than 80% of video frames
  in the last 5 s", as the Harding manual does.

## PEAT (Trace Center)

The Photosensitive Epilepsy Analysis Tool, published by the Trace Center at the University of
Maryland ([PEAT page](https://trace.umd.edu/peat/),
[user guide](https://trace.umd.edu/photosensitive-epilepsy-analysis-tool-peat-user-guide/)).

- Version 1.6, dated 2017-02-15. Windows only. Reads AVI files only; screen capture "does not always
  work". Under Wine it opened only bottom-up uncompressed RGB24, MS Video 1 and Cinepak AVIs, and
  MS Video 1 turned two near-limit passes into fails, so uncompressed input is the safe choice
  ([issue 484](https://github.com/martinfrancois/seizurecheck/issues/484)).
- Its analysis engine (PSEe) is copyright Cambridge Research Systems. Its licence bans commercial
  broadcast, film, home entertainment and game use. It was funded by NIDRR grants.
- Its user guide, section 8, gives the WCAG 2.0 rule: a 341 x 256 px area at 1024 x 768, and the
  WCAG 2.0 red formula (R − G − B) x 320. PEAT 1.6 does not count every red flash that this formula
  counts ([PEAT 1.6 runs](red-flash-definitions.md#7-open-source-and-academic-tools)). It reports general flash, red flash and extended-flash warnings (at least one third
  of the Ofcom failure level in at least 80% of the images over any 5 s). It has no pattern
  analysis.
- Trace's page on its [open-source
  tool](https://trace.umd.edu/open-source-photosensitive-epilepsy-analysis-tool/) says PEAT is
  "breaking in slow motion": it is decaying with age. martinfrancois
  quoted this as the thing seizurecheck must avoid ([ADR 0034](../adr/0034-longevity-measures.md)).

## EA IRIS

[electronicarts/IRIS](https://github.com/electronicarts/IRIS), C++ with OpenCV through vcpkg,
BSD-3-Clause. Facts as of 2026-11-13: 241 stars; releases 1.0.0 (2024-04-01) and 1.1.0 (2024-04-21);
last push 2025-01-14; issues 5, 8, 9 and 10 open; a macOS pull request (4) closed; contributors must
sign a CLA.

Its README says it "is not intended to guarantee, certify or otherwise validate visual content's
compliance with legal, regulatory or other requirements". martinfrancois called this disclaimer his
biggest problem with IRIS; it is where the design interview started
([ADR 0007](../adr/0007-definite-verdict-per-standard-and-version.md)).

What the source of version 1.1.0 does (read on 2026-11-13):

- Thresholds from `appsettings.json`: relative luminance flash threshold 0.1, dark threshold 0.8;
  red flash threshold 20, `RedDarkThreshold` 321; transition tracker maximum 6, minimum 4, extended
  failure when 4 s of a 5 s window are flagged, warning at 4 transitions; flash area proportion
  0.25; pattern detection MinStripes 6, TimeThreshold 0.5, AreaProportion 0.25.
- Area: `Flash::CheckSafeArea` counts the pixels whose value changed at all between two frames. If
  that count is at least 25% of the frame, it returns the change of the whole-frame mean luminance;
  otherwise 0.
- Transitions: `CheckTransition` adds up same-sign differences of the frame mean and resets on a
  sign change, with `TIME_WINDOW` 1.0 s. `IsFlashTransition` tests the darker frame mean against
  0.8.
- Colour: 8-bit BGR converted to linear sRGB through a 256-entry lookup table (`FrameRgbConverter`,
  `cv::LUT`), whatever the file's real transfer function. Relative luminance uses the weights
  0.0722, 0.7152 and 0.2126 in BGR order. No HDR and no 10-bit path.
- Red: the WCAG 2.0 formula. A pixel with a red share of 0.8 or more gets (R − G − B) x 320, cut at
  0, and every other pixel gets 0. The change is that of the whole-frame mean, as for luminance
  ([RedSaturation.h](https://github.com/electronicarts/IRIS/blob/1.1.0/src/RedSaturation.h), read on
  2026-12-23).
- Time: `VideoAnalyser` rounds `avg_frame_rate` to a whole number, and file mode computes timestamps
  as `1000*numFrames/fps`. A time-based frame manager exists only in real-time mode.
- Patterns: off by default; an FFT-based detector with its own thresholds (20% and 10% thresholds,
  contour area 0.00155 of the frame, average light luminance at least 0.25). It fails a pattern
  after 0.5 s, which matches ISO 9241-391:2016, 5.3 d), but it ignores the 20 cd/m2 and 160
  cd/m2 test, motion type and the 40% stationary case. Details in [pattern
  hazards](pattern-hazards.md).
- Output: a per-frame CSV with frame results from 0 to 3. Tests: 8 expected-CSV regression files.

### Two worked examples of the area logic

These come from the interviewing agent's arithmetic on the code above (17:23 UTC), not from a run of
IRIS.

| Case | IRIS arithmetic | IRIS result | Result under the standards |
| --- | --- | --- | --- |
| 30% of the screen flashes from black to 0.3 relative luminance; the rest is still | changed pixels 30%, so the gate opens; mean change 0.30 x 0.3 = 0.09 | no transition, because 0.09 < 0.1 | a flash: each of those pixels changes by 0.3 over 30% of the screen |
| 11% of the screen flashes black to white; the rest has film grain | changed pixels about 100%, so the gate opens; mean change 0.11 x 1.0 = 0.11 | a transition, because 0.11 ≥ 0.1 | no flash: only 11% of the screen flashes |

The first case misses a large flash because the whole-frame mean dilutes it. The second raises a
false alarm because grain makes every pixel count as "changed".

### Where IRIS does not differ

IRIS is already cross-platform, permissively licensed, and has a pattern detector. Pattern detection
is the one area where IRIS had something seizurecheck has to match.

## Apple VideoFlashingReduction

[apple-aiml-research/VideoFlashingReduction](https://github.com/apple-aiml-research/VideoFlashingReduction),
MIT licence, code in Wolfram, MATLAB and Swift/Metal; 190 stars, last push 2026-09-11. Early in the
interview the repository was also seen under the `apple` organisation; which name is current was not
settled.

It is a mitigation method, not a conformance checker. It filters the frame-average luminance (no
per-pixel transitions), snaps the frame rate to the nearest of 24, 25, 30, 50, 60, 90 or 120 Hz,
converts with `(RGB/255).^2.2` and the 0.299/0.587/0.114 weights at a default of 100 nits, and has
no red rule.

## FFmpeg photosensitivity filter

[`vf_photosensitivity.c`](https://github.com/FFmpeg/FFmpeg/blob/n9.1/libavfilter/vf_photosensitivity.c)
(FFmpeg 9.1), part of FFmpeg's libavfilter,
[LGPL](https://github.com/FFmpeg/FFmpeg/blob/n9.1/libavfilter/vf_photosensitivity.c#L7). FFmpeg's
[filter documentation](https://ffmpeg.org/ffmpeg-filters.html#photosensitivity) describes it as
reducing "various flashes in video, so to help users with epilepsy".
[Options](https://github.com/FFmpeg/FFmpeg/blob/n9.1/libavfilter/vf_photosensitivity.c#L58-L66):
`frames` (default 30), `threshold`, `skip`, `bypass` and `blend`. It averages an 8 x 8 grid of cells
([`GRID_SIZE 8`](https://github.com/FFmpeg/FFmpeg/blob/n9.1/libavfilter/vf_photosensitivity.c#L30))
and
[sums RGB differences](https://github.com/FFmpeg/FFmpeg/blob/n9.1/libavfilter/vf_photosensitivity.c#L178-L192).
It has no red rule and names no standard. Like Apple's code it changes footage; it does not give a
verdict.

## Luma (Includia)

A web tool described in a paper by Topaloglu (2022, [archived
PDF](https://web.archive.org/web/20240218211449/https://www.includia.com/luma-paper.pdf); [product
page](https://web.archive.org/web/20250901145459/https://www.includia.com/luma/)). The product page
claims conformance with WCAG 2.3.1 and ITU-R BT.1702-2.

- Per-pixel transitions: a transition runs from a stored start state to the next extremum, with no
  time limit.
- A uniform (box) filter before analysis, meant for WCAG's exception for fine balanced patterns. The
  paper does not state its size. A test checkerboard of 15 x 11 px squares passed at 480 x 360. The
  paper says that a square of 0.1 degree is 16 x 12 px there ([page 7](https://web.archive.org/web/20240218211449/https://www.includia.com/luma-paper.pdf#page=7)). By its own
  10 degree window of 160 x 120 px that is 1 degree, so the squares that passed are about 0.9 degree,
  over nine times the size WCAG exempts.
- WCAG area: one third of the frame's width by one third of its height (160 x 120 at 480 x 360) as a
  sliding 10° window. That is about 2.6 times more lenient than WCAG's 341 x 256 px rectangle on a
  1920 x 1080 frame (2.78% of the frame against 1.05%).
- 10 of its 11 synthetic test videos are on Zenodo, record 7049057. The
  [reference set](../reference-set/README.md#lumas-test-clips) compares them with seizurecheck.
- Red: the WCAG 2.0 formula, in equations 4 to 7 of the paper ([red flash
  definitions](red-flash-definitions.md#7-open-source-and-academic-tools)).
- Analyses the whole frame.

## Other commercial QC tools

Tektronix Cerify uses the HardingFPA OEM interface library under licence from CRS, as the front
matter of its manual says. The PSE section of the
[Cerify user manual 7.7](https://download.tek.com/manual/Cerify-Automated-Video-Content-Verification-System-User-Manual-V7.7.pdf#page=122)
(page 110, read 2026-12-03) offers an "Ofcom 2009 (UK)" and a "NAB 2006 (Japan)" mode and describes
the red, flash and pattern failures against the UK limits. A red flash is a luminance flash whose
flashing goes to and from a saturated red, and a saturated red is red exceeding 80% of the total
colour content. The manual gives no colour-difference threshold. It also states the rules for
luminance flashes, regular patterns and extended failures. The
[7.5 manual](https://download.tek.com/manual/Cerify-Automated-Video-Content-Verification-System-User-Manual-V7.5.pdf#page=101)
(page 89) says the same.

Interra BATON, Venera (which uses the CRS engine), Vidchecker (Telestream; see Vidcheck patent
US10911797B2), Telestream Aurora and Vantage, Hybrik and Hitachi Flicker Check all report against
BT.1702, Ofcom or the Japanese guideline. The documents of theirs that the research read state no
red rule, and apart from the Vidcheck patent below, no measurement method. They repeat the standard's wording, and Hybrik's
documentation says "There are no specific settings". BATON claims "pattern analysis conforming to ITU-R BT.1702" without a method. The
Vidcheck patent averages over a grid of sub-areas and never mentions motion. A Tektronix patent
mentions "20 nit" bar patterns. Nothing was found for Leader, Astrodesign or K-WILL
(UNVERIFIED). Sources and quotes: [red flash definitions](red-flash-definitions.md) and [pattern
hazards](pattern-hazards.md).

## Small open-source projects

| Project | What it is |
| --- | --- |
| [rakeeb-hossain/PEAT_V2](https://github.com/rakeeb-hossain/PEAT_V2) (7★) | Unofficial C++ reimplementation of PEAT; WCAG 2.0 red formula |
| [tokoroten/iris-pse-detection](https://github.com/tokoroten/iris-pse-detection) | Python port of IRIS; `red_ratio >= 0.8` and the WCAG 2.0 formula |
| [gbaloch/pulse](https://github.com/gbaloch/pulse) | Scanline pattern heuristic, self-described "experimental", 25% even for stationary patterns |
| [rajathtirumangalam/flashlint](https://github.com/rajathtirumangalam/flashlint) (0★, GPL-3.0, created 2026-11-04, read on 2026-12-02) | One HTML file that runs in the browser and calls itself an unofficial screening aid. WCAG 2.3.1 and 2.3.2 flash rules and a Harding-style stripe check, on a copy 128, 160 or 256 px wide that the browser decodes and scales. Its 10 degree field is a third of the frame's width and height, its 2.3.2 setting counts a flash on 1% of that field, and its red value is (R - G - B) / 255 x 320 on the 8-bit values once R is at least 80% of R + G + B |

## The Trace Center project

The Trace Center at the University of Maryland announced an [open-source photosensitive epilepsy
analysis tool](https://trace.umd.edu/open-source-photosensitive-epilepsy-analysis-tool/) with the
same goal as seizurecheck. martinfrancois pointed to it as the model for how good seizurecheck
should be.

- Lead: J. Bern Jordan. Funding: NIDILRR grant 90REGE0024; the proposed guidelines also acknowledge
  grant 90REGE0008 and a gift from Meta.
- Stated aim: "Instead of stating 'this may have a hazard', systems could note where the hazard is".
- Intended users: content creators, social platforms and streaming services.
- Published so far ([traceRERC on GitHub](https://github.com/traceRERC)): test media and proposed
  guidelines, no analysis code.
  - [pse-test-media](https://github.com/traceRERC/pse-test-media): a Python/OpenCV generator and
    per-video definitions with expected results, BSD-3-Clause. seizurecheck uses the corrected masks
    at [fad3a64](https://github.com/traceRERC/pse-test-media/commit/fad3a64250bc3f09df107e726fdf88dd121b0ff5)
    of 2026-12-08.
    How seizurecheck uses it is described in [Trace test media](trace-test-media.md).
  - [pseGuidelines](https://github.com/traceRERC/pseGuidelines): the 2024 proposal
    (`pseGuidelines.md`, CC BY 4.0) and the original text from the paper (`guidelinesFromPaper.md`,
    CC BY-ND 4.0), created 2024-01-24, read at commit 48d0c20 of 2024-12-17. Digest: [Trace 2024
    proposal](../standards/trace-2024-proposal.md).
- Papers: Jordan and Vanderheiden 2024, the gap analysis behind the proposal
  ([ACM](https://doi.org/10.1145/3694790),
  [author manuscript](https://pmc.ncbi.nlm.nih.gov/articles/PMC11872230/)); Jordan 2025, which
  describes how the test videos are built ([DOI](https://doi.org/10.1007/978-3-031-93848-1_7),
  [PMC](https://pmc.ncbi.nlm.nih.gov/articles/PMC12249941/)). The 2025 paper lists the existing
  tools and says none of the three open-source tools it names follows any published PSE standard
  ([section 2](https://pmc.ncbi.nlm.nih.gov/articles/PMC12249941/#S2)), but it scores no tool. No
  published per-tool score on Trace's videos was found, so seizurecheck publishing its own would be
  new.

## What a user gets from each tool

Checked on 2026-12-18 at each tool's own page, repository or manual, for the comparison in the
[README](../../README.md#choosing-a-tool). The README's table
is a short extract of this section: a change to one changes the other in the same pull request.
Prices are those the pages state, without VAT.

- **HardingFPA** (Cambridge Research Systems). Sold with an annual or perpetual licence, or rented
  in the UK for a week or more;
  [no prices published](https://www.hardingfpa.com/support/how-to-get-a-hardingfpa-system/). The
  [Desktop](https://www.hardingfpa.com/hardingfpa-for-broadcast/broadcast-industry/hardingfpa-desktop/)
  runs on Windows 10 22H2 or later and macOS 13.6 or later, names "Version 7", checks "Ofcom, Japan
  NAB and ITU-R BT.1702 variants", reads MXF, MOV, AVI and MP4 files with file analysis depending on
  the licence, takes live SDI or HDMI, and shows "frame-by-frame results, colour-coded masks" and a
  PDF certificate. Its method is not published. The UK broadcasters'
  [list of PSE test devices](https://clearcast.co.uk/wp-content/uploads/2024/02/DPP-Supplement-PSE-Test-Devices-v3.4.1-1.pdf#page=2)
  (V3.4.1, last changed 28 February 2020) names it.
- **Online tests with the Harding analyser.** [HardingTest.com](https://hardingtest.com/pricing),
  run by Vanderquest Limited, takes an upload and tests under Ofcom (ITC), Japan NAB 2006 or ITU-R
  BT.1702-3 from £30, and its FAQ, under
  ["What happens after I upload my video?"](https://hardingtest.com/#headingFour), says it
  "automatically emails you your pass or fail certificate" and that page 2 of the report gives the
  "problem timecodes". [OnlineFlashTest.com](https://www.onlineflashtest.com/Default.aspx), by
  Clearcast and Cambridge Research Systems, takes an upload of
  [up to 4 GB](https://www.onlineflashtest.com/HowItWorks.aspx) and tests under Ofcom's guidance for
  [£50 (under 2 minutes) to £350 (under 240 minutes)](https://www.onlineflashtest.com/RateCard.aspx);
  its [formats](https://www.onlineflashtest.com/AcceptedFormats.aspx) are MXF, QuickTime MOV and
  other files of at least 5 seconds, up to 1920 by 1080, and its certificate gives a
  [frame by frame analysis](https://www.onlineflashtest.com/HowItWorks.aspx) of a failure. Both test
  the uploaded file on the services' own systems. None of the three Harding pages says whether the
  analyser's source is available. A search on 2026-12-07 of hardingfpa.com, hardingtest.com and
  onlineflashtest.com, of GitHub's repositories and code (HardingFPA, Harding FPA, hardingtest,
  onlineflashtest) and of GitLab's projects found no published source, and a search of GitHub's
  repositories and GitLab's projects for the same names on 2026-12-09 and again on 2026-12-18 found
  none either, so the README gives all three "❌&nbsp;No" for open source: open source means the
  source is published under an open licence.
- **PEAT 1.6** (Trace Center). [Free](https://trace.umd.edu/peat/), Windows only, reads AVI, and
  states that it applies WCAG 2.0 Success Criterion 2.3.1. Its
  [user guide](https://trace.umd.edu/photosensitive-epilepsy-analysis-tool-peat-user-guide/), in its
  sections 1, 6 and 7, shows luminance and red flash activity as lines on a graph over time, marks
  failing areas in red, and prints reports of the failures;
  [issue 484](https://github.com/martinfrancois/seizurecheck/issues/484) records where its measured
  behaviour differs. Its download is dated 2017-02-15, its analysis engine is proprietary, and "Use
  of PEAT to assess material commercially produced for television broadcast, film, home
  entertainment, or gaming industries is prohibited".
- **EA IRIS.** [Free](https://github.com/electronicarts/IRIS),
  [BSD-3-Clause](https://github.com/electronicarts/IRIS/blob/6b901dee2a3c9f1f22f2ac3848154e9dc8853f48/LICENSE.txt),
  a C++ library, "The cross-platform library", with an example console app, built from source with
  CMake and vcpkg. Its last tagged release is 1.1.0 of 2024-04-21; EA merged newer code on
  2026-12-02 without a tag (commit 6b901dee). It names no standard, writes per-frame CSV or JSON
  results, and its
  [README](https://github.com/electronicarts/IRIS/blob/6b901dee2a3c9f1f22f2ac3848154e9dc8853f48/README.md?plain=1#L3)
  says it "is not intended to guarantee, certify or otherwise validate" compliance.
- **Flash Lint.**
  [Free, GPL-3.0](https://github.com/rajathtirumangalam/flashlint/blob/3369d37f1fc1695ef79d342b2a48027c8d6e7a41/README.md?plain=1#L104),
  runs in the browser with nothing uploaded at its
  [live tool](https://rajathtirumangalam.github.io/flashlint/), applies WCAG 2.3.1 and 2.3.2 on a
  copy 128 to 256 pixels wide, and gives timestamps and the measured value of each finding, which
  "Copy report" saves as text. Its
  [README](https://github.com/rajathtirumangalam/flashlint/blob/3369d37f1fc1695ef79d342b2a48027c8d6e7a41/README.md?plain=1#L55)
  says it "has not been validated against clinical data or the official PEAT or Harding FPA tools".
- **Formats in the README's "Reads" column** (checked 2026-12-18). HardingFPA Desktop: MXF, MOV,
  AVI and MP4. PEAT: AVI; its user guide, section 9, asks for "AVI file format (uncompressed, or
  compressed with a codec that's installed on your computer)", and under Wine compression changed
  near-limit verdicts (issue 484), so the README gives the guide's own words. OnlineFlashTest.com:
  MXF and MOV, and other files through its FFmpeg library or else its DirectShow library, with the
  codecs its formats page lists. Video Audit: MP4, MOV, WEBM, MKV, AVI and M4V. Flash Lint's README:
  "formats your browser can play", MP4 with H.264 or WebM working best. EA IRIS's README names no
  format; its `vcpkg.json` builds OpenCV with FFmpeg, and its test videos are MP4 and AVI, so the
  README gives "None named; its tests use MP4, AVI". HardingTest.com's home page, FAQ and pricing
  page name no format, only lengths from under 2 minutes to 4 hours. The "Accepted Formats" panel
  of its [sign-up page](https://hardingtest.com/sign-up) does (checked 2026-12-18): AVI, MOV, MPG,
  MPEG, M2V, MP4, VOB, WMV, MXF, FLV, QT, PS, 3GP, MKV and M2TS, DPP MXF OP1a included, so the
  README names five of them and links the page. The page is drawn by a script, so its
  [archived copy](https://web.archive.org/web/20261218004144/https://hardingtest.com/sign-up)
  keeps the page but not necessarily the panel; the text is in the site's script bundle
  `8169-0b2596736416a787.js` of build `U2Jll-a-xW7NfS-BIzmbJ`. The panel also names:
  - codecs: Apple ProRes, DNxHD, AVC-Intra, H.264, H.265 (HEVC), MPEG-1/2, DV, DVCPRO and MJPEG.
    AV1 is rejected at upload, also inside an MP4 or MKV file;
  - frame sizes from 320 by 240 to 8192 by 4320, portrait video rotated automatically, an aspect
    ratio from 1:1 to 3:1 and an even analysis height. 4K and 8K need the matching analyser
    licence;
  - frame rates of 23.976, 24, 25, 29.97, 30, 59.94 and 60 interlaced, and 23.976, 24, 25, 29.97,
    30, 50, 59.94, 60, 90 and 120 progressive. Rates are checked against these values.
- **Pass certificates of PEAT and Flash Lint.** Neither PEAT's pages nor Flash Lint's README and
  live tool offer a certificate (checked 2026-12-18), so the README gives both "❌&nbsp;No".
- **Video Audit.** Its [free tool](https://video-audit.com/free-tool) runs in the browser:
  "Processing runs locally in your browser. Video data never leaves your device." It needs "No
  account, signup, or credit card", takes MP4, MOV, WEBM, MKV, AVI and M4V files "Up to ~1 GB
  (browser memory limit)", and lets you choose between "WCAG 2.2 (Web), Ofcom 2017 (UK Broadcast),
  Trace24 (Consensus), and NHK/JBA (Japan Broadcast)". Its pricing page lists less for the free
  tier, "WCAG 2.2 and Trace24 standards, plus partial Ofcom (flash checks)"; the README follows the
  free tool's own page. Its results show a timeline, frame previews with the flashing areas marked,
  and a log of "precise timecodes, failing standards, and hazard sizes". Its
  [pricing](https://video-audit.com/pricing#plans) offers cloud tiers at $29 and $69 a month as an
  early access pilot, which add ITU-R and ISO, "Moving pattern checks" and PDF reports; the $69 Pro
  tier adds an "Official Compliance Pass Certificate". Its [terms](https://video-audit.com/terms),
  sections 1 to 3, call the analysis engine proprietary and forbid reverse engineering it, and say
  that a result with "zero detected violations does NOT warrant or guarantee" that media will not
  provoke seizures. Its [About page](https://video-audit.com/about), under "Meet the Creator", names
  one independent software engineer as its creator. None of the pages read (home, free tool,
  pricing, roadmap, terms, about, and the blog post
  [comparing the standards](https://video-audit.com/blog/seizure-safety-standards-compared))
  describes its method or how it was validated. It is in W3C's
  [list of evaluation tools](https://www.w3.org/WAI/test-evaluate/tools/list/#video-accessibility-audit),
  whose page says that inclusion "does not indicate endorsement by W3C". Nobody has run it on this
  project's test material.
- **UK delivery.** ITV's [AS-11 delivery
  specification](https://assets.ctfassets.net/870j9u9p7ed7/2OA0ey8lWCqz7Ofk5seQRW/9f7485edc3188709cee3cf8e7b74415c/ITV_AS11_PROGRAMME_DELIVERY_SPECIFICATION_Version_6.4_AUGUST_2024.pdf#page=23)
  (version 6.4, August 2024, section 3.2.1) asks for a PDF pass certificate with every programme,
  from a device that meets Ofcom's guidance, and points to the list above. The list says that
  Ofcom has stated that automatic testing devices are "not a guarantee of compliance".

## How seizurecheck differs from IRIS

martinfrancois asked that seizurecheck not be "just making an IRIS remake"
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 17:20:44 UTC). The agent's
answer at 17:23 UTC, with the decisions that later made each line binding:

| Aspect | IRIS, from its code | seizurecheck | Record |
| --- | --- | --- | --- |
| Standard | Names none; mixes WCAG thresholds with a broadcast area rule and its own extended-flash rule | One verdict per named standard and version, each rule traceable to a clause | [ADR 0007](../adr/0007-definite-verdict-per-standard-and-version.md) |
| Flash area | Any changed pixel counts; threshold applied to the frame average | Per-pixel tracking: the same pixels must cross the threshold in both directions | [analysis model](../architecture/analysis-model.md) |
| WCAG area rule | 25% of the whole frame | 25% of any 10° field, from WCAG's 341 x 256 rectangle or a stated viewing condition | [ADR 0021](../adr/0021-viewing-condition-default-with-override.md) |
| Colour | Every file treated as 8-bit sRGB | Transfer function, bit depth and range from the file's metadata, PQ and HLG included | [ADR 0024](../adr/0024-ffmpeg-built-in-behind-a-small-interface.md) |
| Red flash | WCAG 2.0 formula | Each standard's own definition; the ISO definition where a broadcast standard gives none | [ADR 0016](../adr/0016-iso-red-flash-definition-for-broadcast-standards.md) |
| Timing | One second is the average frame rate rounded to whole frames | Frame timestamps, so 29.97 fps, variable and high frame rates are measured in real time | [analysis model](../architecture/analysis-model.md) |
| Patterns | Off by default; no motion class, no 40% case, no 20 or 160 cd/m2 test | Each standard's pattern rule, with public generated pattern tests | [ADR 0012](../adr/0012-regular-patterns-in-version-1.md) |
| Evidence | 8 regression files of its own | Results on the reference set, including all Trace test videos, published with every release | [ADR 0032](../adr/0032-tool-version-and-analysis-version-per-standard.md) |
| Report | Per-frame CSV, no position in the frame | When, where in the frame, the measured values against the limit, and the interpretations relied on | [ADR 0027](../adr/0027-command-defaults-exit-codes-and-report.md) |
| Claim | A disclaimer instead of a verdict | A pass or fail per standard; only the licence's warranty clause as disclaimer | [ADR 0007](../adr/0007-definite-verdict-per-standard-and-version.md) |
| Contributions | Last release April 2024; contributors sign an EA agreement | Active; Apache-2.0 with no contributor agreement | [ADR 0020](../adr/0020-apache-2-0-licence.md) |
