---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Measure red flashes on linear light and count them apart from luminance flashes

Narrowed by [ADR 0334](0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md): a colour is a saturated red when its share is 0.8 or more in the content's own primaries or in BT.709 primaries, and the red rule is read under each of the two tests apart.

Narrowed by [ADR 0457](0457-report-red-transition-luminances.md), which keeps the red test
without a minimum luminance and reports the luminance at each end of the change.

## Context and Problem Statement

martinfrancois decided that a red flash is measured with the ISO definition under every standard
whose text gives no number ([ADR 0016](0016-iso-red-flash-definition-for-broadcast-standards.md)): a
saturated red has a red share R/(R+G+B) of at least 0.8, and the two states differ on the CIE 1976
u'v' diagram. Each rule set keeps the boundary of its own text at exactly 0.2
([ADR 0017](0017-each-rule-set-keeps-its-own-boundaries.md)). That leaves measurement questions
open. Is the share taken from stored or linear values, and in which primaries? Do red and
luminance transitions count together, which WCAG's "and / or" leaves open? What is the
chromaticity of black?

## Decision Drivers

* Trace's red and combined sets state expected results for ITU-R, Ofcom, ISO, WCAG and the Trace
  proposal.
* WCAG says "more than 0.2" and ISO 5.2.3 sets the same limit, the Trace proposal says "0.2 or
  greater", and ADR 0017 keeps both.
* The test must be exact integer arithmetic.

## Considered Options

* Share of stored values, red and luminance transitions in one sequence
* Share of linear values in sRGB primaries for all content, counted separately
* Share of linear values in the content's primaries, counted separately, each rule set with its own boundary

## Decision Outcome

Chosen option: "Share of linear values in the content's primaries, counted separately, each rule
set with its own boundary", because Trace's lists require linear values and separate counting, ISO
Annex C ties the red region to the primaries, and each text states its own boundary.

A red transition exists at a frame when exactly one of the two compared states is a saturated red
and the two are apart by the rule set's distance: more than 0.2 for ITU-R, Ofcom, ISO, WCAG and
NHK/JBA, 0.2 or more for the Trace proposal. A colour is a saturated red when `R > 0` and `R >= 4 *
(G + B)` hold on linear values, so black is not one. Red transitions use the same 66 ms lookback,
runs, windows and area tests as luminance transitions, with their own count. Black has no
chromaticity, and a change between a saturated red and black counts.

Deciding steps of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): step
1b for linear values and separate counts; the texts of ISO Annex C and WCAG for the primaries. No
step answers what the chromaticity of black is: the texts do not mention it, and no Trace definition
has a saturated red against black. The stricter reading applies, so such a change counts. Giving
black the white point's chromaticity would let a saturated red such as (139, 50, 50) flash against
black over the whole frame and pass every rule set. Until a source or a measurement settles it, a
verdict that fails on a red transition against black carries the step 4 note of that procedure.

### Consequences

* Good, because 137 of 138 broadcast expectations and 172 of 176 Trace expectations agree.
* Good, because a video can fail for red alone, for luminance alone or for both, and the report
  can say which.
* Bad, because the red state of every pixel in the lookback is extra memory: the red and black
  flags and two 16-bit coordinates per sample.
* Bad, because very dark pixels have noisy chromaticity. A luminance floor for the red test is an
  open point for measurement on real footage.

### Confirmation

The four red sets and the two combined sets must agree with their lists. Tests must hold a red
share on both sides of 0.8, for example (205, 78, 78) at 0.8003 and (204, 78, 78) at 0.7985, and a
distance on both sides of 0.2 under both boundaries.

## Pros and Cons of the Options

### Share of stored values, red and luminance transitions in one sequence

The share uses the code values as stored, and any transition of either kind adds to one count.

* Good, because it is the least state.
* Bad, because the share of stored values agrees with 117 of 138 broadcast expectations, and one
  merged sequence with 131 of 138.

### Share of linear values in sRGB primaries for all content, counted separately

Linear values, but always converted to sRGB primaries first.

* Good, because one matrix serves all content.
* Bad, because ISO Annex C says the red region differs between sets of primaries, and a saturated
  BT.2020 red would be clipped or judged in the wrong gamut.

### Share of linear values in the content's primaries, counted separately, each rule set with its own boundary

Linear values of the file's own red, green and blue, with separate counts per kind.

* Good, because it meets all drivers.
* Neutral, because no Trace definition has a distance of exactly 0.2; the nearest are 0.1955 and
  0.2017. The two boundaries can only differ on a test seizurecheck generates.

## More Information

The Trace combined sets' README calls the share "gamma corrected". Its colour table shows linear
values: `#CD4E4E` has a share of 0.8003 only on linear values. The Trace authors write that there
is limited information for choosing the 0.2 distance; the report must say so wherever a verdict
rests on a red flash.

2026-12-07: the draft's Annex C, cited here, is Annex E of the published ISO 9241-391:2016, with
the same red share of 0.8 and the same regions for NTSC and for PAL and HDTV
([ADR 0351](0351-the-iso-rule-set-follows-the-published-2016-text.md)).
