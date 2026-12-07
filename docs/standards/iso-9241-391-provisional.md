# ISO 9241-391 (provisional)

ISO 9241-391, "Ergonomics of human-system interaction, Part 391: Requirements, analysis and
compliance test methods for the reduction of photosensitive seizures". First published 2016,
reaffirmed 2021. It grew out of the ISO workshop agreement IWA 3:2005. There is no 2010 edition of
Part 391.

- Where to get it: buy it from ISO ([catalogue page](https://www.iso.org/standard/56350.html)) or a
  national standards body. Not freely available.
- What seizurecheck is built from: the German draft E DIN EN ISO 9241-391:2014-04 (the same text as
  ISO/DIS 9241-391:2014, 21 pages; it replaced the draft of 2013-01). The owner holds a copy and may
  not share it. The draft is not in this repository and is never quoted. Everything below restates
  the draft in our own words with its clause numbers, plus what public sources report about the
  standard. Nobody on the project has read the published 2016 text.
- Therefore every ISO verdict is a provisional verdict, labelled as such in the report
  ([ADR 0009](../adr/0009-six-rule-sets-in-version-1.md)). The label can come off once the published text is read and the
  rule set is checked against it; that needs someone to buy the 2016 edition.
- Draft read in full on 2026-11-13.

## Clause map of the 2014 draft (restated)

| Clause | Content, in our words | Kind |
| --- | --- | --- |
| 3.1 | Defines a flash as a pair of opposing changes in relative luminance | Definition |
| 4 | Lists the image factors: luminance and contrast, share of the visual field, flashes per unit time, fast cuts, colour for red flashes, duration, and for patterns the stripes, their number and area, motion, contrast and duration | Informative |
| 5.1 | General; a note says the requirements rest on data from screens of at most 200 cd/m2 and at most 60 inches (152 cm); another says interactive media such as games can only be judged on typical sequences | Informative notes |
| 5.2.1 | Harmful flashes must be avoided. A flash counts when opposing luminance changes are 20 cd/m2 or more with the darker image below 160 cd/m2; the flashes fail when their simultaneous area totals more than a quarter of the displayed screen and there are more than 3 and fewer than 65 of them in any one second | Requirement |
| 5.2.2 | Fast cuts must be avoided when they produce harmful flashing areas | Requirement |
| 5.2.3 | Harmful red flashes must be avoided regardless of luminance change: a change between a saturated red and a colour more than 0.2 apart on the CIE 1976 UCS diagram, with the same area (more than a quarter) and count (more than 3, fewer than 65 per second) conditions; a note points to Annex C | Requirement |
| 5.2.4 | Flashing longer than 5 s may be a risk even when 5.2.1 to 5.2.3 are met; no limit | Informative |
| 5.2.5 | A prior warning is required when the images cannot be adjusted to meet 5.2.1 and 5.2.3 | Requirement |
| 5.3.1 | Harmful regular patterns should be avoided (a recommendation, not a requirement): clearly discernible stripes in any direction, parallel or radial, curved or straight; stationary patterns with more than 8 light-dark pairs over more than 40% of the screen, or changing patterns (direction change, oscillation, flashing, contrast reversal) with more than 5 pairs over more than 25%; stripes differing by 20 cd/m2 or more with the darker stripe below 160 cd/m2; lasting 0.5 s or longer. Note 1: smooth flow in one direction is not harmful. Note 2: checkerboards are not provocative, while text can be when its spacing forms such stripes | Recommendation |
| 6.1 to 6.3 | Conformance: measure flashes from the video signal (Fig. 1 signal flow), using the voltage-to-luminance relation in Annex D; Fig. 2 is an example flowchart for flashes and red flashes; conformance means meeting every applicable requirement, and a claim to meet the recommendations must state the assessment procedure | Conformance |
| Annex C | Saturated red: a red share R/(R+G+B) of at least 80%, with R, G and B from 0 to 1 as in the relative luminance definition; Fig. C.1 shows the saturated-red region on the 1976 diagram for NTSC and for PAL and HDTV | Informative |
| Annex D | Typical relation between luminance voltage and screen luminance | Informative |
| Annex E | Viewing environment: preferred viewing distances from 160 cm to 450 cm as screens grow from 18 cm to 90 cm (citing BT.500); 20 cm minimum for portable devices (citing ISO 9241-307); lower screen luminance and brighter surroundings lower risk. In picture heights the two distances are 9 and 5. Without a stated viewing condition seizurecheck takes the coarse end of the pattern band from 9 picture heights and the fine end from 3.2 ([ADR 0339](../adr/0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md)) | Informative |
| Annex F | Example checklist; its requirement list names 5.2.1, 5.2.2, 5.2.3 and 5.2.5; one checklist item speaks of simultaneous and adjacent flashes | Informative |

## Boundary wording

Restated from the draft, since the draft cannot be quoted:

- luminance change: 20 cd/m2 **or more**;
- darker image: **below** 160 cd/m2;
- area: **more than** a quarter of the displayed screen;
- count: **more than 3 and fewer than 65** flashes in any one second;
- red difference: **more than** 0.2 on the 1976 UCS diagram;
- saturated red: red share **at least** 80% (Annex C, informative).

The Trace paper reports ISO's luminance boundary as "more than 20 cd/m2" in its text and "≥ 20" in a
table; the draft says 20 or more. WCAG 2.2, which cites ISO for its red note, also says "more than
0.2".

## What the draft leaves undefined or differs on

| Point | Where seizurecheck settles it |
| --- | --- |
| The published 2016 text may differ from the 2014 draft | Provisional verdict label ([ADR 0009](../adr/0009-six-rule-sets-in-version-1.md)) |
| 3.1 defines a flash in relative luminance while 5.2.1 sets limits in cd/m2 | [ADR 0042](../adr/0042-photometric-model-per-standard-and-content-type.md): the limits of 5.2.1 are applied in cd/m2 on a 200 cd/m2 screen |
| No pacing exception (ITU-R and Ofcom have one) | Not an omission to fill: the rule set has none |
| The 65-per-second upper bound lets a mix of fast and slow flashing escape (Trace paper) | [ADR 0047](../adr/0047-fast-flashes-merge-under-iso-and-the-trace-proposal.md): flashes at 65 per second or faster merge into two transitions and count together with the slow ones |
| No HDR rule; data only from screens up to 200 cd/m2, where a darker image of 160 cd/m2 or more leaves a change of at most 40 cd/m2 | [ADR 0333](../adr/0333-ofcom-and-iso-take-the-hdr-flash-limits-of-itu-r-bt1702.md): PQ and HLG content gets the HDR limits of ITU-R BT.1702-3, the draft's 20 cd/m2 below 160 cd/m2 and a Michelson contrast of more than 1/17 from there on, for flashes and for stripes; not discussed in the interview |
| How a transition and a simultaneous area are measured | [ADR 0325](../adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md): per pixel, within 66 ms and between turning points, however long a change takes, each counted apart; [ADR 0157](../adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md) and [ADR 0045](../adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md); the whole model is in the [analysis model](../architecture/analysis-model.md) |
| Flashing longer than 5 s (5.2.4) | [ADR 0035](../adr/0035-extended-flashing-is-a-warning.md); the measure is in [ADR 0051](../adr/0051-extended-flashing-warning-at-four-runs-for-80-percent-of-five-seconds.md) |
| Prior viewer warning (5.2.5) | [ADR 0160](../adr/0160-a-verdict-judges-the-pictures-and-viewer-warnings-stay-out-of-the-report.md): the verdict judges the pictures alone, a viewer warning changes no verdict, and the report does not mention the clause |
| How distinct stripes must be to count, regularity, pattern area method | The [pattern model](../architecture/pattern-model.md): stripes that meet the critical difference between 0.41 and 18.5 cycles per degree ([ADR 0094](../adr/0094-stripes-count-when-they-differ-by-the-flash-critical-difference.md), [ADR 0095](../adr/0095-pattern-band-of-0-41-to-18-5-cycles-per-degree.md)), found as chains of edges along scan lines ([ADR 0096](../adr/0096-find-patterns-by-chains-of-edges-along-scan-lines.md)), with the area of each connected pattern ([ADR 0099](../adr/0099-pattern-area-is-the-pixels-of-one-connected-pattern.md)) |
| 5.3.1 is a recommendation | [ADR 0093](../adr/0093-four-rule-sets-judge-regular-patterns-with-itu-r-numbers-for-nhk-jba.md): a pattern over its limits is a failure of the provisional rule set, and the failure says that the clause is a recommendation |
| What a checkerboard is (note 2); how slow a drift is stationary and what flows smoothly (note 1) | [ADR 0097](../adr/0097-checkerboards-are-not-counted.md) and [ADR 0100](../adr/0100-pattern-motion-classes-from-polarity-flips.md) |
| Viewing distance for patterns | [ADR 0339](../adr/0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md) |
| Red boundary "more than 0.2" against Trace's "0.2 or greater" | [ADR 0017](../adr/0017-each-rule-set-keeps-its-own-boundaries.md) |
| Annex C draws the saturated-red region for NTSC and for PAL and HDTV, and names no wider primaries | [ADR 0334](../adr/0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md): a share of 0.8 or more in the content's own primaries or in BT.709 primaries, and the red rule read under each of the two tests apart |
