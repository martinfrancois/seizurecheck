---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Choose the photometric model per standard and content type

Narrowed by [ADR 0332](0332-content-that-states-a-display-gamma-of-2-2-is-measured-with-that-power.md):
content that states a display gamma of 2.2 is measured with a 2.2 power under the rule sets that
measure SDR video on BT.1886, and with the Ofcom table model under Ofcom and ISO.

Narrowed by [ADR 0333](0333-ofcom-and-iso-take-the-hdr-flash-limits-of-itu-r-bt1702.md): on PQ
and HLG content with the darker state at 160 cd/m2 or more, Ofcom and ISO count a Michelson
contrast of more than 1/17, the HDR limit of ITU-R BT.1702-3, where this record found no
transition.

Narrowed by [ADR 0562](0562-an-animated-image-without-colour-tags-is-read-as-srgb.md): an animated
image without colour tags is read as sRGB also where it stores Y'CbCr.

## Context and Problem Statement

Every limit seizurecheck checks is a luminance in cd/m2 or a share of a maximum luminance. A video
file stores code values. The standards name different displays: ITU-R BT.1702-3 Annex 2 Table 1
uses BT.1886 with white at 200 cd/m2, Ofcom Annex 1 says a gamma of 2.2 may be assumed and prints
a voltage table, WCAG defines relative luminance with the sRGB formula, and ISO 9241-391 draws a
curve in an informative annex. None says what to do with sRGB content under a broadcast standard,
with a file that has no colour tags, or with HDR content under a standard that has no HDR rule.
Which transfer function and which white level does each rule set use for each kind of content?

## Decision Drivers

* A standard's own table or formula decides where it has one.
* Trace's test media state expected results for ITU-R, Ofcom and ISO on sRGB content.
* One threshold test must be able to run against several rule sets.
* The choice must be data, so that a new edition of a standard can change it.

## Considered Options

* One model per standard, whatever the content
* One model per content type, whatever the standard
* A model per standard and content type, with sRGB content always decoded as sRGB

## Decision Outcome

Chosen option: "A model per standard and content type, with sRGB content always decoded as sRGB",
because it is the only option that both follows each standard's own table for video and reproduces
Trace's expected results: a prototype agrees with 137 of 138 expectations for ITU-R, Ofcom and ISO
with sRGB decoding at 200 cd/m2, with 110 using a pure 2.2 power and with 105 using a pure 2.4
power.

The table of models is in [Analysis model](../architecture/analysis-model.md#photometric-model).
In short: sRGB content, and RGB without a tag, uses the sRGB transfer function with white at
200 cd/m2 under every rule set. SDR video uses BT.1886 with white 200 and black 0 under ITU-R,
WCAG, the Trace proposal and NHK/JBA, and the curve `L = 200 * ((v + 19) / 719) ^ 2.2` fitted to
Ofcom's table under Ofcom and ISO. PQ and HLG use the luminances of ITU-R BT.1702-3 Table 1 under
every rule set. Ofcom and ISO have no HDR rule, so their SDR limits apply to the displayed
luminance. Y'CbCr without tags is read as SDR video, BT.709 above 576 lines and BT.601 otherwise,
narrow range.

Deciding steps of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): step
1b for sRGB content (Trace's lists); each standard's own table for SDR video, with step 1a for ISO
(Ofcom's table); step 1c for files without tags (what FFmpeg-based players do); the stricter reading
for Ofcom's and ISO's limits on HDR content, where the other reading is no verdict. Under WCAG, PQ
and HLG content gets the ITU-R luminances and the wording of WCAG's own Understanding page, a
Michelson contrast of 1/17 or greater ([ADR 0017](0017-each-rule-set-keeps-its-own-boundaries.md)).

### Consequences

* Good, because Trace's lists become tests for three standards without any conversion.
* Good, because each video rule set matches the table printed in its own standard.
* Bad, because the same grey can have a different luminance under ITU-R and Ofcom, which the
  report must explain when two verdicts differ for that reason.
* Bad, because a file's tags decide the model, and wrong tags give a wrong verdict. The report
  lists the colour description it used.

### Confirmation

The agreement table in [Trace test media](../research/trace-test-media.md) shows the three
transfer functions side by side. Once the photometry code exists, its tests must hold code values
on both sides of 20 and 160 cd/m2 for each model: for BT.1886 the 10-bit codes 400 (20.06) and 863
(160.37) from ITU-R Table 1, for the Ofcom model 234 mV (20.1) and 631 mV (160.2).

## Pros and Cons of the Options

### One model per standard, whatever the content

Each standard would use the display it names: BT.1886 for ITU-R, gamma 2.2 for Ofcom and ISO, sRGB
for WCAG.

* Good, because it reads each text literally.
* Bad, because it contradicts Trace's lists: 27 of 138 expected results change with a 2.2 power
  and 32 with a 2.4 power.
* Bad, because sRGB images and screen recordings would be measured as if they were television
  signals.

### One model per content type, whatever the standard

Each content type would have one transfer function, and all standards would share one luminance.

* Good, because it is the least code and state.
* Bad, because Ofcom's printed table and ITU-R's printed table give different luminances for the
  same signal, and one of the two rule sets would contradict its own standard.

### A model per standard and content type, with sRGB content always decoded as sRGB

Each rule set holds a small table from content type to transfer function and white level.

* Good, because it meets every driver.
* Neutral, because rule sets with the same entry share one computed luminance plane.
* Bad, because the table has 24 entries to test.

## More Information

Fit of the Ofcom table, 31 rows from 0 to 700 mV: the fitted curve reproduces 30 rows after
rounding to 0.1 cd/m2, largest error 0.19 cd/m2. A pure 2.2 power reproduces 1 row, a pure 2.4
power 1, sRGB 2, BT.1886 with a 0.1 cd/m2 black level and gamma 2.2 2, and with gamma 2.4 3.
ISO 9241-391 Annex D shows only a typical curve; it takes Ofcom's model because the two share
their flash limits and the 200 cd/m2 screen. Reading files without tags follows what FFmpeg and
mpv do. Look at this record again when a standard publishes a new table or when the published ISO
text has been read.

2026-12-07: the published ISO 9241-391:2016 has been read. Its informative Annex F, the 2016
letter of the draft's Annex D, prints the same 31 rows as Ofcom's table, the rows at 234 mV and
631 mV included, so the ISO rule set uses ISO's own table
([ADR 0351](0351-the-iso-rule-set-follows-the-published-2016-text.md)).
