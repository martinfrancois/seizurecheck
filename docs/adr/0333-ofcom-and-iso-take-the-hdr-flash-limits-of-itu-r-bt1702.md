---
status: accepted
date: 2026-12-07
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Ofcom and ISO 9241-391 take the HDR flash limits of ITU-R BT.1702-3

Narrowed by [ADR 0351](0351-the-iso-rule-set-follows-the-published-2016-text.md): the published ISO 9241-391:2016 has no rule for HDR content
either, so this record holds for ISO as written, and ISO verdicts are no longer provisional.

## Context and Problem Statement

Ofcom's Annex 1, paragraph 3, and ISO 9241-391, 5.2.1 of the 2014 draft, count a flash when two
opposing changes are 20 cd/m2 or more and the darker image is below 160 cd/m2. Both texts were
written for a screen that ends at 200 cd/m2: Ofcom's footnote 2 assumes peak white there, and a
note to 5.1 of the ISO draft says its data come from screens of at most 200 cd/m2. On such a
screen a darker image of 160 cd/m2 or more leaves room for a change of at most 40 cd/m2. Neither
text has a rule for HDR content. The ISO rule set is encoded from the 2014 draft, and every
verdict under it is provisional.

[ADR 0042](0042-photometric-model-per-standard-and-content-type.md) applied the two numbers to
the displayed luminance of PQ and HLG content as they stand. It weighed that against giving no
verdict and called it the stricter of the two. Under it, no change between two states of 160 cd/m2
or more is a transition, however large.
[Issue 415](https://github.com/martinfrancois/seizurecheck/issues/415) showed what that passes: a
PQ picture that changes between 199.3 and 1,004.2 cd/m2 over the whole frame, six and a quarter
times a second for two seconds, passed Ofcom and ISO and failed the other four rule sets. The
change is 805 cd/m2, a Michelson contrast of 0.67.

Which critical difference do the Ofcom and the ISO rule set apply to PQ and HLG content whose
darker state is at 160 cd/m2 or more?

## Decision Drivers

* A missed hazard is the worse error, and no harmless material may fail without evidence.
* A published source decides before a measurement or a judgement does
  ([ADR 0015](0015-four-step-procedure-for-interpretations.md), step 1), and another standard's
  number for the same thing comes first among the sources (step 1a).
* Each rule set keeps the boundaries its own text states
  ([ADR 0017](0017-each-rule-set-keeps-its-own-boundaries.md)): below 160 cd/m2 the two texts
  state theirs.
* No verdict on SDR content may move. Both texts state their rule for a screen of 200 cd/m2, and
  SDR content is that case.
* The pattern rule counts stripes by the flash critical difference
  ([ADR 0094](0094-stripes-count-when-they-differ-by-the-flash-critical-difference.md)), so the
  choice decides bright HDR stripes as well.

## Considered Options

* The two numbers of each text on the displayed luminance, as ADR 0042 chose
* The HDR limits of ITU-R BT.1702-3, Guideline 1: from 160 cd/m2 on, more than 1/17
* The same limits with "1/17 or more"
* 20 cd/m2 or more at every level
* No verdict on HDR content

## Decision Outcome

Chosen option: "The HDR limits of ITU-R BT.1702-3, Guideline 1: from 160 cd/m2 on, more than
1/17", because step 1a of the four-step procedure answers the gap, and ADR 0042 did not weigh
this reading.

ITU-R BT.1702-3 (11/2023) is the one text of this family that says what its flash rule means on
HDR content. Its Annex 1, Guideline 1, has the same two numbers as Ofcom and ISO, 20 cd/m2 and
160 cd/m2, and the same screen of 200 cd/m2 for SDR programmes. For HDR programmes it adds that
a darker image of 160 cd/m2 or more makes a flash at a Michelson contrast of more than 1/17.
Note 6 to Annex 1 shows that this continues the same curve: 20 cd/m2 above 160 cd/m2 is a
contrast of 20 / (160 + 180), which is 1/17. So the two limits meet at 160 cd/m2, and the borrowed
one changes nothing below it. At the meeting point "more than" decides: a change of exactly
20 cd/m2 counts with the darker image just below 160 cd/m2 and not at 160 cd/m2 itself, as under
ITU-R.

Three more published sources carry the same numbers past 160 cd/m2 with a contrast limit, and
none reads them as ending there:

* the NHK/JBA guideline (revision of 1 April 2020), whose reading for HDR content with regions
  above 200 cd/m2 asks for more than 1/8 of the darker state from 160 cd/m2 on, the same limit
  ([NHK/JBA digest](../standards/nhk-jba-2020.md));
* the Understanding page of WCAG 2.3.1, which sends content outside sRGB to the ITU-R limits and
  words the contrast as 1/17 or greater ([WCAG digest](../standards/wcag-2-3-1.md));
* the Trace Center 2024 proposal, which applies a contrast of 1/17 or more to all content
  ([Trace digest](../standards/trace-2024-proposal.md)).

A tool maker's published list points the same way (step 1c). The Harding FPA site names its modes
"Ofcom/ITC" and "ITU-R BT.1702-3 (Netflix, Amazon Prime, HDR10, HLG & non-UK)"
([existing tools](../research/existing-tools.md)). It names HDR10 and HLG under the ITU-R mode
only. The list shows which mode the maker offers for HDR material, not how the tool measures it.

The Ofcom and the ISO rule set therefore encode, with `lo` and `hi` the darker and the brighter
luminance:

| Content | Darker state | A transition needs |
| --- | --- | --- |
| any | `lo < 160 cd/m2` | `hi - lo >= 20 cd/m2`, each text's own rule |
| PQ or HLG | `lo >= 160 cd/m2` | `17 * (hi - lo) > hi + lo`, from ITU-R BT.1702-3 |
| SDR | `lo >= 160 cd/m2` | nothing; no transition exists, as each text says |

The boundary is the one the ITU-R rule set encodes, "more than 1/17"
([ADR 0052](0052-itu-r-guideline-1-wording-decides-the-hdr-flash-boundary.md)). Stripes of a
regular pattern count by the same critical difference, as ITU-R's Attachment 1 to Annex 1 ties
the difference between the bars to the one of a flash.

The interpretation is `hdr-limits-from-itu-r`. It replaces `no-hdr-rule-so-the-sdr-limits-apply`,
which was classed as having no lenient reading. The reading of ADR 0042 is its lenient reading.
Evaluating it would take a second transition detection for a flash and a second pattern check
for stripes, so a luminance flash failure or a pattern failure on HDR content names it among the
readings not evaluated. The class in the code names the transition detection, the stage of the
flash rule the limit belongs to.

This narrows ADR 0042 in one point: what Ofcom's and ISO's limits are on HDR content from a
darker state of 160 cd/m2 on. The luminance PQ and HLG content is measured at, and everything
ADR 0042 says about SDR content, stay.

### Consequences

* Good, because the flash of issue 415 fails all six rule sets, in PQ and in HLG.
* Good, because the three broadcast rule sets now detect HDR transitions with one critical
  difference and share the stage: with ITU-R, Ofcom and ISO selected, PQ or HLG content takes two
  luminance detection stages where it took four.
* Bad, because an Ofcom or ISO verdict on HDR content rests on a number that neither text
  contains. Every such verdict lists the interpretation, and a failure names its lenient reading.
* Bad, because on HDR material a change of more than 1/17 between two bright states is now a
  transition under Ofcom and ISO, and two such stripes a pair, for example between 1,004 and
  1,139 cd/m2. A video fails only when the rule's count and area are reached as well. ITU-R
  counted these changes before, for flashes and for stripes.
* Neutral, because a change of exactly 1/17 stays no luminance transition under Ofcom and ISO, as
  under ITU-R.
  [What a pass does not cover](../what-a-pass-does-not-cover.md) lists it.
* Neutral, because no SDR result moves: the critical difference for SDR content is untouched, and
  the Trace digests of `crates/seizurecheck-core/tests/flash/result_digest.rs` hold unchanged.

### Confirmation

`a_pq_flash_between_200_and_1_000_cd_m2_fails_every_rule_set`,
`an_hlg_flash_between_200_and_1_000_cd_m2_fails_every_rule_set` and the tests on both sides of
1/17 and of 160 cd/m2 in `crates/seizurecheck-core/tests/flash/hdr.rs`;
`pq_exactly_1_17_at_exactly_160_cd_m2` there for the pass at exactly 1/17; the stripes of
`crates/seizurecheck-core/tests/pattern/photometry.rs`;
`each_rule_set_has_an_explicit_rule_for_hdr_content`,
`bright_hdr_states_need_a_michelson_contrast_compared_as_each_text_words_it` and
`ofcom_and_iso_list_the_hdr_limit_they_take_from_itu_r` in
`crates/seizurecheck-core/tests/rule_set.rs`. For what a failure names,
`a_bright_hdr_flash_failure_under_ofcom_and_iso_names_the_limit_taken_from_itu_r` and
`a_red_flash_failure_on_hdr_content_does_not_name_the_luminance_limit` in `tests/flash/hdr.rs`.
The two rule sets take the constant of the ITU-R rule set, `HDR_BRIGHT_STATE_CONTRAST`, so the
three cannot drift apart.

## Pros and Cons of the Options

### The two numbers of each text on the displayed luminance, as ADR 0042 chose

A change of 20 cd/m2 or more with the darker state below 160 cd/m2 is a transition, and a change
between two states of 160 cd/m2 or more is none.

* Good, because it uses only numbers the two texts contain.
* Bad, because the condition on the darker image was written for a screen where 40 cd/m2 is the
  largest change it leaves out. On PQ content it leaves out changes of up to 9,840 cd/m2.
* Bad, because it passes flashing that every other rule set fails, as issue 415 measured.

### The HDR limits of ITU-R BT.1702-3, Guideline 1: from 160 cd/m2 on, more than 1/17

PQ and HLG content gets ITU-R's rule for HDR programmes: each text's 20 cd/m2 below 160 cd/m2,
and a Michelson contrast of more than 1/17 from there on.

* Good, because a published standard with the same numbers states it, and three more sources
  agree.
* Good, because the limit is continuous at 160 cd/m2 and equal to each text's own rule below it.
* Bad, because the number comes from outside the two texts.

### The same limits with "1/17 or more"

As above, with the comparison of the note under Figure 3 of ITU-R's Annex 2, which WCAG's
Understanding page and the Trace proposal repeat.

* Good, because it also counts a contrast of exactly 1/17.
* Bad, because the source taken is ITU-R, and its rule set encodes Guideline 1's "more than" by
  ADR 0052. Two comparisons for one borrowed rule would make Ofcom and ISO stricter than the
  text they borrow from.

### 20 cd/m2 or more at every level

Drop the condition on the darker image for HDR content, so that 20 cd/m2 counts between any two
states. Figure 1 of BT.1702-3 draws this as a dashed line and says the area above it would count
if the criterion were a luminance difference in the bright part too.

* Good, because it is the strictest reading.
* Bad, because no source adopts it: Guideline 1 chose the contrast instead. A change of 20 cd/m2
  at 1,000 cd/m2 is a contrast of 0.0099, a sixth of the 1/17 that the texts with a rule for
  bright states count, so it would fail material without evidence that it is a hazard.

### No verdict on HDR content

The two rule sets refuse PQ and HLG content, because their texts do not cover it.

* Good, because it claims nothing the texts do not say.
* Bad, because a user who must meet Ofcom's rules with an HDR master gets no answer, where a
  published source for one exists.

## More Information

The luminances are those of the PQ and HLG formulas of ITU-R BT.2100, evaluated with 60-digit
decimal arithmetic outside the code base: PQ code values 571 and 723 at 10 bit, narrow range, are
199.30 and 1,004.19 cd/m2, and HLG code values 720 and 940 are 201.74 and 1,000 cd/m2 on the
display of 1,000 cd/m2.

The reference set holds no HDR file among its real footage, so no recorded result of real
footage moves. Look at this record again when Ofcom publishes guidance for HDR programmes, or
when the published text of ISO 9241-391 has been read.
