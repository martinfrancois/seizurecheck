# ITU-R BT.1702-3

Recommendation ITU-R BT.1702-3 (11/2023), "Guidance for the reduction of photosensitive epileptic
seizures caused by television". Approved in English; edition history printed on the text:
2005-2018-2019-2023. Earlier editions: BT.1702-0 (02/2005), -1 (07/2018), -2 (10/2019).

- Where to get it: free PDF from ITU,
  [R-REC-BT.1702-3-202311-I](https://www.itu.int/dms_pubrec/itu-r/rec/bt/R-REC-BT.1702-3-202311-I!!PDF-E.pdf);
  [edition list](https://www.itu.int/rec/R-REC-BT.1702/en).
- Read in full on 2026-11-13. The boundary wording below was checked against the PDF on the same
  day. Quotes are short extracts from the free ITU text; the PDF itself is not in this repository.
- seizurecheck offers this edition only ([ADR 0010](../adr/0010-current-editions-only-one-wcag-choice.md)). The UK delivery
  rules (DPP012 v2.0) also accept BT.1702-2.

## Structure

| Part | Content | Binding for seizurecheck |
| --- | --- | --- |
| Annex 1, Guideline 1 | Potentially harmful flashing images | Yes: the flash rule |
| Annex 1, Guideline 2 | Potentially harmful patterns, in words only | Yes: the pattern rule ([ADR 0012](../adr/0012-regular-patterns-in-version-1.md)) |
| Annex 1, Notes 1 to 6 | Regional variations, luminance assumptions, overscan, the HDR curve | Measurement assumptions |
| Attachment 1 to Annex 1 (informative) | Numbers for patterns, "used by some administrations" | Used for the pattern numbers |
| Annex 2 | Luminance measurement; Table 1 maps 10-bit code values to cd/m2; Fig. 3 notes 1 and 2 | Measurement assumptions |
| Annex 3 | Example framework for a unified measurement specification (Fig. 4) | Informs the analysis pipeline |
| Annex 4 | Filtering in receivers | Not relevant to verdicts |
| Annex 5 | Viewing environments (well-lit room, at least two metres) | Not relevant to verdicts |

## The flash rule (Annex 1, Guideline 1)

A flash is a pair of opposing changes in luminance: up then down, or down then up.

- Darker image below 160 cd/m2: the two images differ by "20 cd/m2 or more". This applies to SDR and
  HDR programmes.
- Darker image "not less than 160 cd/m2": the difference is "more than 1/17 Michelson contrast",
  with Michelson contrast defined as (L_high − L_low)/(L_high + L_low). This applies to HDR
  programmes only. More than 1/17 Michelson equals a brighter image more than 1.125 times the darker
  one, a change of more than 1/8 of the darker level.
- Red: "Irrespective of luminance, a transition to or from a saturated red is also potentially
  harmful." No definition.
- Isolated single, double or triple flashes are acceptable. A sequence fails when both hold:
  - "the combined area of flashes occurring concurrently occupies more than 25% of the displayed
    (see Note 4) screen area"; and
  - "there are more than three flashes (i.e. six changes in luminance as described above) within any
    one-second period".
- Pacing exception: successive flashes whose leading edges are "separated by 360 ms or more" in a 50
  Hz environment, or "334 ms or more" in a 60 Hz environment, are acceptable whatever their
  brightness or area.
- Rapidly changing image sequences such as fast cuts count when they make areas of the screen flash.
- Flashing "lasting more than five seconds might constitute a risk even when it complies". No limit
  is given.

Notes to Guideline 1: Note 1, regional or distributor variations exist; Note 2, video level is not
screen brightness and Annex 2 gives the mapping; Note 3, SDR peak white is assumed at 200 cd/m2 and
HLG at 1,000 cd/m2 (Note 3 does not mention PQ; Annex 2 gives 10,000 cd/m2 for PQ); Note 4, overscan
"in the range 3.5% to ±1%", which looks like a typo for Ofcom's "3.5% ± 1%"; Note 5, automatic
analysers can help; Note 6, the curve in Figs. 1 and 2 and the identity 1/17 = ((160 + 20) −
160)/((160 + 20) + 160), which is why the two regions meet at 160 cd/m2.

## The pattern rule (Guideline 2 and Attachment 1 to Annex 1)

Guideline 2: harmful patterns are light and dark pairs of clearly discernible stripes in any
orientation, parallel or radial, curved or straight, including rows of repeated elements such as
polka dots; changing, oscillating, flashing or reversing stripes are more harmful than stationary
ones.

Attachment 1 (informative): a pattern may be harmful when it has "more than five light and dark
pairs of clearly discernible stripes" and either

- the stripes are stationary and the pattern occupies "more than 40% of the displayed screen area";
  or
- the stripes change direction, oscillate, flash or reverse in contrast and the pattern occupies
  "more than 25% of the displayed screen area".

The luminance difference between dark and light bars must be the same as for a harmful flash under
Guideline 1. Patterns that "obviously flow smoothly across, into, or out of the screen in one
direction" are exempt. No duration is given. The numbers are in Attachment 1 to Annex 1, which is
informative.

## Luminance measurement (Annex 2)

Peak white: 200 cd/m2 for SDR, 1,000 cd/m2 for HLG, 10,000 cd/m2 for PQ, under the BT.500 "home
viewing environment". Table 1 lists 10-bit code values with SDR (BT.1886), PQ and HLG screen
luminance; for BT.709 content V = (D − 64)/876. Fig. 3 Note 1: code 400 gives 20.1 cd/m2 for SDR
(377 for PQ, 362 for HLG). Fig. 3 Note 2: code 863 gives 160.4 cd/m2 for SDR (552 gives 161.7 for
PQ, 687 gives 160.7 for HLG). Annex 2 also says harmful flashes and patterns "can be expected to be
obviously discernible".

## The HDR boundary, checked against the text

The decisions source flagged this boundary for checking because two secondary sources disagreed. The
ITU text itself states it two ways:

| Place in BT.1702-3 | Content | Darker image | Brighter image counts as a flash when |
| --- | --- | --- | --- |
| Annex 1, Guideline 1, second bullet | PQ and HLG | "not less than 160 cd/m2" | "a difference of more than 1/17 Michelson contrast" |
| Annex 1, Guideline 1, second bullet | SDR | "not less than 160 cd/m2" | never: the bullet is for "HDR programmes only" |
| Annex 2, Fig. 3 Note 2 | PQ and HLG | "above this level" (161.7 cd/m2 PQ, 160.7 HLG, from code values) | "Michelson luminance contrast is 1/17 or more" |
| Annex 2, Fig. 3 Note 2 | SDR | "above this level" (160.4 cd/m2, from a code value) | the same |

WCAG's Understanding page for 2.3.1 repeats the Annex 2 form ("160 cd/m2 or more", "1/17 or
greater"), and the Trace paper quotes ITU as "equals or exceeds 1/17". Fig. 1 also carries an
annotation that, if the criterion were based on luminance difference even in the brighter part of
HDR images, the area above a dashed 20 cd/m2 line would also count as harmful; Guideline 1 does not
adopt that reading.

What differs in practice:

- On HDR content, a flash whose Michelson contrast is exactly 1/17 with the darker image at or above
  160 cd/m2 fails under Annex 2 and passes under Guideline 1.
- On HDR content with the darker image between 160 cd/m2 and the level of Note 2, the two disagree on
  which branch applies: a contrast in Guideline 1, still a change of 20 cd/m2 in Annex 2. On SDR
  content Guideline 1 has no rule there.
- On SDR content the two differ over the whole band above 160 cd/m2. Under Annex 2 a flash between a
  darker image of 165 cd/m2 and white at 200 cd/m2 counts, with a contrast of 0.096. Under
  Guideline 1 it does not. With the darker image at 180 cd/m2 the contrast to white is 0.053, below
  1/17, and neither counts it. A level above white, which a narrow-range file can hold, extends the
  band: from 200 to 246.67 cd/m2 the contrast is 0.104.

Guideline 1 is the rule; Annex 2 is guidance on measurement and maps its levels from rounded code
values. So the text points to "more than 1/17" with the split at 160 cd/m2, for HDR content only, and [ADR 0008](../adr/0008-standards-text-decides-over-harding.md) says the
standard's own rule text decides.

[ADR 0052](../adr/0052-itu-r-guideline-1-wording-decides-the-hdr-flash-boundary.md) confirms this reading.
Tests just above and just below exactly 1/17 and exactly 160 cd/m2 are on the list of tests
seizurecheck must generate in the [analysis model](../architecture/analysis-model.md). The NHK/JBA
HDR reading uses "160 or above" and "more than 1/8" in the same way
([NHK/JBA digest](nhk-jba-2020.md)).

## What the text leaves undefined

| Gap | Where seizurecheck settles it |
| --- | --- |
| What a saturated red is and how large a change counts | [ADR 0016](../adr/0016-iso-red-flash-definition-for-broadcast-standards.md) |
| How a transition is measured (per pixel or not, how slow it may be, how changes accumulate) | [ADR 0325](../adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md): per pixel, a change that reaches the critical difference within 66 ms and one between turning points, however long it takes, each counted apart; [ADR 0157](../adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md): runs of transitions counted once in a half-open second. The whole model is in the [analysis model](../architecture/analysis-model.md), the sources in [flash measurement details](../research/flash-measurement-details.md) |
| How "concurrent" areas are added up | [ADR 0045](../adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md): the pixels that each exceed the count limit add up, wherever they are |
| The pacing exception at frame rates other than 50 Hz and 60 Hz environments | [ADR 0157](../adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md): counted on the timestamps, at every frame rate; not discussed in the interview. [ADR 0449](../adr/0449-the-leading-edge-allowance-is-read-leniently-in-either-direction.md): the exception follows from the count only when the rises and the falls are both that far apart, and a failure says when it rests on that |
| Motion and noise compensation (Annex 3 names the step, gives no method) | Open. Step 2 of [ADR 0015](../adr/0015-four-step-procedure-for-interpretations.md) measured a candidate on harmless footage. It passes content that flashes, so motion and noise stay in the flash count ([ADR 0140](../adr/0140-motion-stays-in-the-flash-count.md)). A second candidate keeps what flashes failing and changes too little to be adopted ([ADR 0156](../adr/0156-a-shift-test-with-a-return-test-is-not-adopted-either.md)). A third passes flashes that the tests pin ([ADR 0178](../adr/0178-one-shift-for-the-whole-picture-is-not-adopted-either.md)). A flash on an object that moves is counted over the whole frame without compensation ([ADR 0465](../adr/0465-a-flash-that-moves-is-counted-over-the-whole-frame.md)), and every report names some of them as not checked ([ADR 0159](../adr/0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md)) |
| De-interlacing (Annex 3 says de-interlace first, gives no method) | Open. The [analysis model](../architecture/analysis-model.md#open-points-for-measurement-on-real-footage) names a place for it, and the code has no such stage. An interlaced file the field model admits is also measured field by field, each field shown on its own ([ADR 0364](../adr/0364-an-interlaced-file-is-measured-as-frames-and-as-fields.md)). The report of any other file with an interlaced frame names flashes between its two fields as not checked ([ADR 0159](../adr/0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md)) |
| Flashing longer than five seconds | [ADR 0035](../adr/0035-extended-flashing-is-a-warning.md); the measure is in [ADR 0051](../adr/0051-extended-flashing-warning-at-four-runs-for-80-percent-of-five-seconds.md), [ADR 0448](../adr/0448-extended-flashing-times-red-flashes-apart-from-luminance-flashes.md) and [ADR 0472](../adr/0472-extended-flashing-counts-small-areas-over-the-count-limit.md) |
| Overscan (Note 4) | [ADR 0036](../adr/0036-analyse-the-whole-frame.md) |
| The HDR boundary at exactly 1/17 and at 160 cd/m2 | [ADR 0052](../adr/0052-itu-r-guideline-1-wording-decides-the-hdr-flash-boundary.md): Guideline 1 as written |
| SDR content with the darker image at 160 cd/m2 or more (Guideline 1 applies the Michelson rule to HDR only) | [ADR 0052](../adr/0052-itu-r-guideline-1-wording-decides-the-hdr-flash-boundary.md): no transition exists there for SDR content |
| "Clearly discernible" stripes, regularity, how pattern area is measured | The [pattern model](../architecture/pattern-model.md): stripes that meet the critical difference between 0.41 and 18.5 cycles per degree ([ADR 0094](../adr/0094-stripes-count-when-they-differ-by-the-flash-critical-difference.md), [ADR 0095](../adr/0095-pattern-band-of-0-41-to-18-5-cycles-per-degree.md)), found as chains of edges along scan lines ([ADR 0096](../adr/0096-find-patterns-by-chains-of-edges-along-scan-lines.md)), with the area of each connected pattern ([ADR 0099](../adr/0099-pattern-area-is-the-pixels-of-one-connected-pattern.md)) |
| Pattern duration | [ADR 0098](../adr/0098-a-pattern-counts-once-it-has-been-on-screen-for-half-a-second.md): 0.5 s or longer, ISO's number |
| Checkerboards; how slow a drift is stationary and what flows smoothly | [ADR 0097](../adr/0097-checkerboards-are-not-counted.md) and [ADR 0100](../adr/0100-pattern-motion-classes-from-polarity-flips.md) |
| Viewing distance for patterns | 3 to 9 picture heights ([ADR 0339](../adr/0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md) and [ADR 0431](../adr/0431-the-default-pattern-band-reaches-from-3-to-9-picture-heights.md)) |
| Who may override: Note 1 allows regional and distributor variations | seizurecheck reports against the Recommendation's text only |
| In which primaries the red share is read, which decides whether the same light is a saturated red in a BT.709 file and in a wide-gamut one | [ADR 0334](../adr/0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md): a share of 0.8 or more in the content's own primaries or in BT.709 primaries, and the red rule read under each of the two tests apart |
