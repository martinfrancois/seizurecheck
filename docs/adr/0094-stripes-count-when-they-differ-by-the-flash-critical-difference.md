---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Stripes count when they differ by the rule set's flash critical difference

Narrowed by [ADR 0333](0333-ofcom-and-iso-take-the-hdr-flash-limits-of-itu-r-bt1702.md): on PQ
and HLG content Ofcom and ISO count a pair of stripes whose darker stripe is at 160 cd/m2 or more
when their Michelson contrast is more than 1/17, where the table of this record gives them the
SDR limit alone.

## Context and Problem Statement

Ofcom and ITU-R speak of "clearly discernible" stripes, ISO 5.3.1 has the same condition in
its own words, and none says how to measure it. The texts do give a luminance condition:

- Ofcom Annex 1, paragraph 5.1 (iii): the darker bars are below 160 cd/m2 and differ from the
  lighter bars by 20 cd/m2 or more.
- ITU-R BT.1702-3, Attachment 1 to Annex 1: the difference between dark and light bars is the
  same as for a harmful flash under Guideline 1.
- ISO 9241-391 (2014 draft), 5.3.1: stripes differ by 20 cd/m2 or more with the darker stripe
  below 160 cd/m2.
- NHK/JBA rule 3: nothing.

Wilkins, Emmett and Harding (2005) write that stripes differing by more than 3 cd/m2 can be a
problem. Annex 2 of BT.1702-3 says harmful patterns "can be expected to be obviously
discernible", which is no threshold. When do two neighbouring areas count as a light and a dark
stripe, and what does "clearly discernible" add?

## Decision Drivers

* A text's own number decides
  ([ADR 0008](0008-standards-text-decides-over-harding.md),
  [ADR 0017](0017-each-rule-set-keeps-its-own-boundaries.md)).
* One luminance per pixel and rule set, the one photometry already produces for flashes.
* The test must be an integer comparison
  ([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md)).

## Considered Options

* The flash critical difference of the rule set, and nothing more
* The flash critical difference plus a contrast ratio for "clearly discernible"
* 3 cd/m2, the stripe definition of Wilkins 2005

## Decision Outcome

Chosen option: "The flash critical difference of the rule set, and nothing more", because three
of the four texts state it, and the fourth is filled from them by step 1a of the
[four-step procedure](0015-four-step-procedure-for-interpretations.md).

| Rule set | SDR content | HDR content (PQ, HLG) | Source |
| --- | --- | --- | --- |
| ITU-R BT.1702-3 | darker below 160 cd/m2 and 20 cd/m2 or more | the same, and with the darker stripe at 160 cd/m2 or above a Michelson contrast above 1/17 | Attachment 1 to Annex 1, by its reference to Guideline 1 |
| Ofcom Annex 1 | darker below 160 cd/m2 and 20 cd/m2 or more | the same | paragraph 5.1 (iii) |
| ISO 9241-391 (provisional) | darker below 160 cd/m2 and 20 cd/m2 or more | the same | 5.3.1 |
| NHK/JBA | 20 cd/m2 or more | darker below 160 cd/m2: 20 cd/m2 or more; else more than 1/8 of the darker stripe | rule 1 (2), by step 1a |

- The luminance of a pixel is the one the rule set's photometric model gives
  ([ADR 0042](0042-photometric-model-per-standard-and-content-type.md)).
- NHK/JBA names no contrast for patterns. ITU-R's attachment says how a standard with a flash
  rule fills this: the pattern difference is the flash difference. seizurecheck applies that
  sentence to NHK/JBA with NHK/JBA's own flash numbers
  ([ADR 0050](0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md)).
- "Clearly discernible" adds no second contrast test. A stripe counts when it meets the critical
  difference against its neighbours and its width lies in the band of spatial frequencies that
  [ADR 0095](0095-pattern-band-of-0-41-to-18-5-cycles-per-degree.md) sets. Finer stripes are not
  discernible at the viewing condition, and that record measures it.
- The difference is measured between the extremes of neighbouring stripes along a line, not
  between means. A stripe with a soft edge or a sine profile counts when its peak and the
  neighbouring trough meet the difference.
- Contrast has no tolerance. Every edge of a pattern must reach the critical difference on its
  own. The stripes of one pattern may differ among themselves in luminance, because the texts
  compare a dark bar with the light bar next to it and ask for nothing more.

### Consequences

* Good, because the pattern check reads the same luminance planes as the flash check and adds no
  photometry.
* Good, because the same pattern on HDR content is judged by ITU-R's and NHK/JBA's HDR readings.
* Bad, because a pattern of 3 to 20 cd/m2 passes, although Wilkins 2005 calls it a possible
  problem. No rule text restricts it.
* Bad, because a bright pattern with both stripes at 160 cd/m2 or above passes under Ofcom, ISO
  and ITU-R for SDR content and fails under NHK/JBA. Each follows its own text.
* Neutral, because measuring extremes makes a thin bright line count as a stripe at its peak
  luminance.

### Confirmation

The tests in the [pattern model](../architecture/pattern-model.md#tests-seizurecheck-must-generate)
hold stripes that differ by 19.998 and 20.002 cd/m2, and stripes whose darker side is 159.82 and
161.39 cd/m2. The second pair passes under ITU-R, Ofcom and ISO and fails under NHK/JBA.

## Pros and Cons of the Options

### The flash critical difference of the rule set, and nothing more

A light and a dark stripe are two neighbouring runs of pixels whose extremes meet the rule set's
critical difference.

* Good, because the number is the text's own for three rule sets.
* Good, because one comparison serves flashes and patterns.
* Bad, because a pattern that just meets 20 cd/m2 on a bright surround is hard to see and still
  counts.

### The flash critical difference plus a contrast ratio for "clearly discernible"

A stripe would also need a Michelson contrast above some value, such as the 0.2 where Wilkins,
Darby and Binnie (1979) saw the risk begin to rise.

* Good, because it would drop faint patterns on a bright surround.
* Bad, because no text states a ratio for SDR content, so the number would be seizurecheck's.
* Bad, because it is more lenient than the texts as written.

### 3 cd/m2, the stripe definition of Wilkins 2005

Any two areas more than 3 cd/m2 apart would be stripes.

* Good, because it is the only stripe definition in the literature.
* Bad, because Ofcom, ITU-R and ISO state 20 cd/m2, and a text decides over a paper.

## More Information

The prototype's results for the four contrast tests are in the
[pattern prototype](../research/pattern-prototype.md). It ran on sRGB content only. HDR content
is in the list of tests the implementation must generate.

martinfrancois was not asked about this decision and was not told before it was made. It is on
the list for his review in the pull request that added this record.
