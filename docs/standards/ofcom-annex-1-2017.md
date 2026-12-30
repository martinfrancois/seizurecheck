# Ofcom guidance note on flashing images and regular patterns

Annex 1 to Ofcom's guidance notes for Section 2 (Harm and offence) of the Broadcasting Code, "Ofcom
Guidance Note on Flashing Images and Regular Patterns in Television". The guidance notes are Issue
Twelve of 18 July 2017. Annex 1 itself was first issued as an ITC guidance note in November 1994,
revised in September 1999, revised and re-issued by the ITC in July 2001, amended editorially in
June 2002, and re-issued as Ofcom notes on 25 July 2005.

- Where to get it: free PDF from Ofcom,
  [section-2-guidance-notes.pdf](https://www.ofcom.org.uk/siteassets/resources/documents/tv-radio-and-on-demand/broadcast-guidance/programme-guidance/broadcast-code-guidance/section-2-guidance-notes.pdf#page=19),
  where Annex 1 starts on page 19 of the PDF.
  Ofcom's site blocks some automated downloads; martinfrancois supplied the copy that was read. The
  2001 ITC text is [on Ofcom's
  site](https://www.ofcom.org.uk/siteassets/resources/documents/tv-radio-and-on-demand/broadcast-guidance/gn_flash.pdf)
  and in an [archive
  copy](https://web.archive.org/web/20210402125242id_/https://www.ofcom.org.uk/__data/assets/pdf_file/0021/16248/gn_flash.pdf).
- Read in full on 2026-11-13. Quotes are short extracts from the free Ofcom text; the PDF is not in
  this repository.
- Harding FPA treats Ofcom and ITU-R as one mode in its HD manual 3.6.0. seizurecheck gives each its own
  verdict ([ADR 0009](../adr/0009-six-rule-sets-in-version-1.md)); the texts differ in the pacing exception (frames
  against milliseconds), HDR (none in Ofcom) and the status of the pattern numbers. The
  Harding FPA site names HDR10 and HLG under its ITU-R mode only ([existing tools](../research/existing-tools.md)).

## Rule 2.12 of the Broadcasting Code

Flashing images and patterns can cause seizures; the guidance notes say "a warning should only be
used in place of the guidelines if editorially justified", and point to Annex 1.

## The flash rule (Annex 1, paragraphs 2 to 4)

- Paragraph 3: a harmful flash is a pair of opposing changes in luminance "of 20 candelas per square
  metre (cd.m-2) or more". It "applies only when the screen luminance of the darker image is below
  160 cd.m-2". "Irrespective of luminance, a transition to or from a saturated red is also
  potentially harmful."
- Paragraph 3.1.1: isolated single, double or triple flashes are acceptable. A sequence is "not
  permitted when both the following occur":
  - (i) "the combined area of flashes occurring concurrently occupies more than one quarter of the
    displayed (see note 3) screen area"; and
  - (ii) "there are more than three flashes within any one-second period". Successive flashes whose
    leading edges are "separated by 9 frames or more are acceptable, irrespective of their
    brightness or screen area".
- Paragraph 4: fast cuts are provocative if they make areas of the screen flash; the same
  constraints apply.
- Paragraph 2: "a sequence of flashing images lasting more than 5 seconds might constitute a risk
  even when it complies". No limit is given.

## The pattern rule (paragraphs 5 and 5.1)

- Paragraph 5: a harmful regular pattern "contains clearly discernible stripes when there are more
  than five light-dark pairs of stripes in any orientation", parallel or radial, curved or straight,
  including rows of repeated elements such as polka dots. Patterns that "obviously flow smoothly
  across, into, or out of the screen in one direction" are exempt.
- Paragraph 5.1: harmful patterns are "not permitted" when
  - (i) the stripes are stationary and the pattern occupies "more than 40% of the displayed screen
    area"; or
  - (ii) the stripes change direction, oscillate, flash or reverse in contrast and the pattern
    occupies "more than twenty five per cent of screen area";
  - and in either case (iii) "the screen luminance of the darker bars in the pattern is below 160
    cd.m-2 and differs from the lighter bars by 20 cd.m-2 or more".
- Unlike ITU-R, where the numbers sit in an informative attachment, Ofcom states the pattern limits
  as rules. Unlike ISO, Ofcom has no duration condition.

## Footnotes and the measurement appendix

- Footnote 1: a display gamma of 2.2 may be assumed for electrical measurements.
- Footnote 2: pictures are assumed to be shown in the BT.500 "home viewing environment" with peak
  white at 200 cd.m-2.
- Footnote 3: overscan "in the range 3.5% ± 1%" (EBU R95-2000).
- Luminance measurement appendix, notes 1 and 2: a luminance voltage of 234 mV gives 20.1 cd.m-2,
  and 631 mV gives 160 cd.m-2.

## What the text leaves undefined

| Gap | Where seizurecheck settles it |
| --- | --- |
| Saturated red | [ADR 0016](../adr/0016-iso-red-flash-definition-for-broadcast-standards.md) |
| "9 frames" at frame rates other than the 25 fps the note was written for (it says European pictures refresh 50 times a second with 25 Hz interlace flicker; 9 frames at 25 fps is 360 ms, the ITU figure) | [ADR 0157](../adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md): 9 frames are read as 360 ms; not discussed in the interview. [ADR 0449](../adr/0449-the-leading-edge-allowance-is-read-leniently-in-either-direction.md): the allowance follows from the count only when the rises and the falls are both that far apart, and a failure says when it rests on that. ITU-R BT.1702-0 has the same sentence with nine frames for 50 Hz and ten frames for 60 Hz ([ADR 0287](../adr/0287-the-eight-broadcast-trace-videos-keep-their-measured-failures.md)) |
| How a transition is measured and how concurrent areas add up | [ADR 0325](../adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md): per pixel, within 66 ms and between turning points, however long a change takes, each counted apart; [ADR 0157](../adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md) and [ADR 0045](../adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md); the whole model is in the [analysis model](../architecture/analysis-model.md), the sources in [flash measurement details](../research/flash-measurement-details.md) |
| HDR: the note has no HDR rule; it assumes gamma 2.2 at 200 cd.m-2, where a darker image of 160 cd.m-2 or more leaves a change of at most 40 cd.m-2 | [ADR 0333](../adr/0333-ofcom-and-iso-take-the-hdr-flash-limits-of-itu-r-bt1702.md): PQ and HLG content gets the HDR limits of ITU-R BT.1702-3, the note's 20 cd/m2 below 160 cd/m2 and a Michelson contrast of more than 1/17 from there on, for flashes and for stripes. [ADR 0042](../adr/0042-photometric-model-per-standard-and-content-type.md): SDR video uses a curve fitted to the note's voltage table; not discussed in the interview |
| Flashing longer than 5 seconds | [ADR 0035](../adr/0035-extended-flashing-is-a-warning.md); the measure is in [ADR 0051](../adr/0051-extended-flashing-warning-at-four-runs-for-80-percent-of-five-seconds.md), [ADR 0448](../adr/0448-extended-flashing-times-red-flashes-apart-from-luminance-flashes.md) and [ADR 0472](../adr/0472-extended-flashing-counts-small-areas-over-the-count-limit.md) |
| Overscan (footnote 3) | [ADR 0036](../adr/0036-analyse-the-whole-frame.md) |
| "Clearly discernible", regularity, pattern area measurement | The [pattern model](../architecture/pattern-model.md): stripes that meet the critical difference between 0.41 and 18.5 cycles per degree ([ADR 0094](../adr/0094-stripes-count-when-they-differ-by-the-flash-critical-difference.md), [ADR 0095](../adr/0095-pattern-band-of-0-41-to-18-5-cycles-per-degree.md)), found as chains of edges along scan lines ([ADR 0096](../adr/0096-find-patterns-by-chains-of-edges-along-scan-lines.md)), with the area of each connected pattern ([ADR 0099](../adr/0099-pattern-area-is-the-pixels-of-one-connected-pattern.md)) |
| No duration for patterns | [ADR 0098](../adr/0098-a-pattern-counts-once-it-has-been-on-screen-for-half-a-second.md): 0.5 s or longer, ISO's number |
| Checkerboards; how slow a drift is stationary and what flows smoothly | [ADR 0097](../adr/0097-checkerboards-are-not-counted.md) and [ADR 0100](../adr/0100-pattern-motion-classes-from-polarity-flips.md) |
| Viewing distance for patterns | 3 to 9 picture heights ([ADR 0339](../adr/0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md) and [ADR 0431](../adr/0431-the-default-pattern-band-reaches-from-3-to-9-picture-heights.md)) |
| Rule 2.12 lets an editorially justified viewer warning stand in for the guidelines | [ADR 0160](../adr/0160-a-verdict-judges-the-pictures-and-viewer-warnings-stay-out-of-the-report.md): the verdict judges the pictures alone, a viewer warning changes no verdict, and the report does not mention it |
| In which primaries the red share is read, which decides whether the same light is a saturated red in a BT.709 file and in a wide-gamut one | [ADR 0334](../adr/0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md): a share of 0.8 or more in the content's own primaries or in BT.709 primaries, and the red rule read under each of the two tests apart |
