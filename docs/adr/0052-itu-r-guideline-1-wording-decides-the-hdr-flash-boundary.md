---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# ITU-R Guideline 1 decides the flash boundary for bright images, and only for HDR content

## Context and Problem Statement

ITU-R BT.1702-3 states its limit for flashes between bright images twice, with different boundaries.
Annex 1 Guideline 1 says that for HDR programmes with a darker image "not less than 160 cd/m2" a
flash is "a difference of more than 1/17 Michelson contrast". Note 2 under Figure 3 of Annex 2 says
"1/17 or more" for levels "above" 160 cd/m2. The Trace Center's paper and WCAG's Understanding page
repeat the second form. [ADR 0017](0017-each-rule-set-keeps-its-own-boundaries.md) and the [ITU-R
digest](../standards/itu-r-bt-1702-3.md) left the choice to the change that designs the measurement.
The digest also asks what applies to SDR content whose darker image is at 160 cd/m2 or more, where
Guideline 1 names no flash at all. Which wording does the ITU-R rule set encode?

## Decision Drivers

* The standard's text decides ([ADR 0008](0008-standards-text-decides-over-harding.md)), and each
  rule set keeps the boundaries of its own text (ADR 0017).
* The two wordings differ in three places: at a Michelson contrast of exactly 1/17 with the darker
  image at 160 cd/m2 or above; for a darker image between 160 cd/m2 and the level the note takes from
  a code value, 160.4 cd/m2 for SDR, 161.7 for PQ and 160.7 for HLG; and on SDR content over the
  whole band above 160 cd/m2. There the note gives SDR a limit, and Guideline 1 keeps the contrast
  rule to HDR programmes.
* A test at the boundary needs one expected result.

## Considered Options

* Guideline 1 as written
* The note under Figure 3 of Annex 2
* The stricter of the two at every point

## Decision Outcome

Chosen option: "Guideline 1 as written", because Guideline 1 is the rule a verdict cites, while
Annex 2 explains how to measure luminance and takes its levels from rounded code values.

The ITU-R rule set encodes, with `lo` and `hi` the darker and the brighter luminance:

| Content | Darker image | A transition needs |
| --- | --- | --- |
| any | `lo < 160 cd/m2` | `hi - lo >= 20 cd/m2` |
| PQ or HLG | `lo >= 160 cd/m2` | `17 * (hi - lo) > hi + lo` |
| SDR | `lo >= 160 cd/m2` | nothing; no transition exists |

HDR content is content with a PQ or HLG transfer function. This was checked in the published PDF
of BT.1702-3 (11/2023), not in a secondary source.

No step of the [four-step procedure](0015-four-step-procedure-for-interpretations.md) decides
here. The standard's own text does, which comes before the procedure.

### Consequences

* Good, because every row cites one sentence of Guideline 1.
* Bad, because the rule has a gap of one point: a darker image of exactly 160 cd/m2 with a brighter
  one of exactly 180 has a Michelson contrast of exactly 1/17 and is no transition, while 159.99
  and 179.99 are one. Annex 2's wording would close the gap.
* Bad, because ITU-R and WCAG differ at exactly 1/17 although WCAG's Understanding page points to
  ITU-R. WCAG's own sentence says "1/17 or greater", and the WCAG rule set follows it.
* Neutral, because SDR content can hold a change of 20 to 40 cd/m2 between two images above
  160 cd/m2, and the ITU-R rule set finds no transition there. Ofcom and ISO limit their rule to a
  darker image below 160 cd/m2 in the same way. The Trace proposal applies its contrast rule to
  all content.

### Confirmation

Generated tests for the ITU-R rule set hold PQ content with a darker image of exactly 160 cd/m2 and
just below, a Michelson contrast of exactly 1/17 and one step above, and BT.709 content with a
darker image above 160 cd/m2 and the largest change SDR allows. The constants cite Guideline 1 and
this record.

## Pros and Cons of the Options

### Guideline 1 as written

The rule set uses "not less than 160 cd/m2" and "more than 1/17", and applies the contrast rule to
HDR content only.

* Good, because the verdict follows the sentence it cites.
* Bad, because of the one-point gap described above.

### The note under Figure 3 of Annex 2

The rule set uses "1/17 or more", as the note, the Trace Center's paper and WCAG's Understanding
page do.

* Good, because the limit is continuous at 160 cd/m2: a 20 cd/m2 change is a transition on both
  sides.
* Bad, because a verdict against ITU-R would contradict the guideline's own sentence at exactly
  1/17.

### The stricter of the two at every point

The rule set uses "1/17 or more" and also applies the contrast rule to SDR content.

* Good, because it errs toward reporting.
* Bad, because the text settles both points, and the stricter reading is for gaps the text leaves
  open, not for sentences it states.

## More Information

Trace's test media can't separate the options: all definitions are sRGB content, and switching the
contrast rule on or off for the broadcast lists changes no result (137 of 138 agree either way, see
the candidate table in [Trace test media](../research/trace-test-media.md)). The boundaries of all
six rule sets as encoded are listed in the [analysis
model](../architecture/analysis-model.md#boundaries-as-encoded).

### Correction of 2026-12-23: Annex 2 also gives SDR content a limit above 160 cd/m2

This record first said that the two wordings differ only at exactly 1/17 and between 160 and about
160.4 cd/m2 ([issue 419](https://github.com/martinfrancois/seizurecheck/issues/419)). Note 2 under
Figure 3 gives its level for SDR, PQ and HLG and then one contrast rule for all three. So on SDR
content the two also differ wherever both images are above that level and at least 1/17 apart. A
change from 165 cd/m2 to white at 200 cd/m2, a contrast of 0.096, is a flash under the note and none
under Guideline 1. Up to white, the darker image can go up to about 178 cd/m2. A narrow-range file
can also hold levels above white, at 8 bits up to 246.67 cd/m2, which seizurecheck keeps. A change
from 200 cd/m2 to that level, a contrast of 0.104, is then one more flash that only the note counts,
and the darker image can go up to about 219 cd/m2.

The option to follow the note would therefore also count flashes between two bright SDR images, as
the Trace proposal does. The options above weigh the contrast rule on SDR content only under "The
stricter of the two at every point".

The decision stands, also for SDR content:

* Guideline 1 defines the harmful flash, and it says of the contrast rule that it is for HDR
  programmes only. The first rule, below 160 cd/m2, it gives to SDR and HDR programmes. That is a
  statement about SDR content, not a gap.
* Note 2 of Guideline 1 sends the reader to Annex 2 for the relation between signal level and screen
  luminance. Annex 2 is there to measure the luminance that Guideline 1 judges. Its note does not
  say that it widens the guideline.
* BT.1702-2 (10/2019) has the same two sentences. BT.1702-0 and BT.1702-1, from before the HDR rule,
  count no flash with the darker image at 160 cd/m2 or more, in the rule and in the note alike.
  Ofcom Annex 1 paragraph 3 does the same.

No published finding was found that applies the note to SDR content. The Trace proposal applies its
contrast rule to all content, so its rule set fails such flashing.
