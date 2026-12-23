---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# Red flashes under ITU-R, Ofcom and NHK/JBA use the ISO definition

## Context and Problem Statement

ITU-R BT.1702-3 and Ofcom Annex 1 say transitions to or from saturated red are harmful, without a
number. ITU-R adds that "more explicit definitions and detection criteria will also be required".
NHK/JBA asks that flashing of "vivid red" be treated with particular care, without a definition; NHK
wrote in 1998 that it uses unpublished in-house values. ISO 9241-391 (5.2.3, Annex C) and WCAG 2.2
do define a red flash: one state with a red share R/(R+G+B) of at least 0.8, and a change of more
than 0.2 in the CIE 1976 UCS (u'v') diagram.

martinfrancois asked for research before choosing
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 18:20:15 UTC):

> Q6 can you find out what other tools or similar do or what is considered the right approach? What
> would you recommend?

What it found (18:40:39 UTC):

- No vendor publishes a red rule for the broadcast standards. Harding FPA reports "transitions to or
  from a saturated red" without a threshold; Vidchecker, Baton, Venera, Hybrik and Hitachi Flicker
  Check repeat the standard's sentence. The UK DPP list has no red criterion. A later finding of
  2026-12-03 corrects the first sentence: the PSE section of the manual of Tektronix Cerify, which
  licenses the Harding engine, defines a saturated red as red exceeding 80% of the total colour
  content, and gives no colour-difference threshold ([Cerify user manual 7.7, page
  110](https://download.tek.com/manual/Cerify-Automated-Video-Content-Verification-System-User-Manual-V7.7.pdf#page=122)).
  The maker of the Harding FPA published a rule in 2004, found on 2026-12-23 (More Information).
- No open-source tool implements the ISO rule. IRIS and two smaller tools use the WCAG 2.0
  formula; FFmpeg's filter and Apple's flash reduction have no red rule. PEAT's user
  guide prints the formula too, but PEAT 1.6 does not count every red flash the formula counts ([martinfrancois's runs of
  2026-12-06](https://github.com/martinfrancois/seizurecheck/issues/432#issuecomment-7484167779)).
- TV Tokyo published an in-house definition in 2014: hue between 106° and 90° on an NTSC
  vectorscope, saturation 50% or more.
- Trace's 48 broadcast red test videos apply the ISO definition to ITU-R and Ofcom. Trace has no red
  videos for NHK/JBA and notes that many of its failing red flashes "would pass" the Japanese
  guideline.
- The 0.8 share first appears in a 2007 WCAG working group email; the Trace paper calls its origin
  "unclear", possibly a Harding working definition. The Trace authors admit "limited information for
  picking a color difference threshold".

Which red-flash interpretation do ITU-R, Ofcom and NHK/JBA use?

## Decision Drivers

* An interpretation should come from another standard's number first
  ([ADR 0015](0015-four-step-procedure-for-interpretations.md), step 1).
* It should agree with Trace's test videos where they exist.
* The NHK/JBA text names red in its first rule, so a reading with no red check undercuts it.

## Considered Options

* The ISO definition for all three
* The ISO definition for ITU-R and Ofcom, TV Tokyo's definition for NHK/JBA
* The ISO definition for ITU-R and Ofcom, no red check for NHK/JBA
* The WCAG 2.0 formula for all three

## Decision Outcome

Chosen option: "The ISO definition for all three", because it is the only complete red definition in
a published standard, WCAG adopted it, and Trace's red videos expect it for ITU-R and Ofcom.

The definition: a pair of opposing transitions where one state is a saturated red (red share at
least 0.8 on linear values) and the two states differ by more than 0.2 in u'v'. It fails on each
standard's own area and count limits. Under NHK/JBA, red gets no relaxed 5-per-second tier, because
the text asks for particular care.

Origin: interview decision by martinfrancois, Q6 as asked again after the research, 2026-11-13. His
answer ([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 18:41:04 UTC):

> 1

This was the agent's recommendation, which added that TV Tokyo's definition be recorded as the
alternative considered for Japan and that the report "say plainly that the 0.2 threshold has thin
evidence behind it".

### Consequences

* Good, because one red measurement serves all six rule sets, with only the limits differing.
* Good, because ITU-R and Ofcom red verdicts can be checked against Trace's 48 red videos.
* Bad, because the NHK/JBA red verdict goes further than Trace's reading and has no outside test
  material. The report shows the red rule as a named interpretation, so a broadcaster can see when a
  fail comes from it alone.
* Bad, because the 0.2 threshold rests on thin evidence, and the report must say so.
* Neutral, because the boundary at exactly 0.2 differs between rule sets: ISO and WCAG say "more
  than 0.2", the Trace proposal "0.2 or greater". [ADR 0017](0017-each-rule-set-keeps-its-own-boundaries.md) keeps
  each.

### Confirmation

The ITU-R and Ofcom rule sets match the expected result on all of Trace's broadcast red test videos,
taking the expected results from each set's CSV list, which is authoritative (the per-video JSON
files mark these videos "pass" for every standard). Generated NHK/JBA red tests sit just above and
below the 0.2 difference and the 0.8 share. The report test checks that a red fail under ITU-R,
Ofcom or NHK/JBA names this interpretation and the note on the 0.2 threshold.

## Pros and Cons of the Options

### The ISO definition for all three

Red share of at least 0.8, colour change of more than 0.2, each standard's own area and count
limits, no relaxed tier for red under NHK/JBA.

* Good, because it is published, measurable and tested by Trace for two of the three.
* Bad, because for NHK/JBA it is seizurecheck's reading, not Japanese practice.

### The ISO definition for ITU-R and Ofcom, TV Tokyo's definition for NHK/JBA

TV Tokyo's hue and saturation window on an NTSC vectorscope for the Japanese rule set.

* Good, because it is closer to Japanese broadcast practice.
* Bad, because it is one broadcaster's house rule, written for analogue NTSC signals.
* Bad, because it says which colours are red without saying how big a change makes a flash, so that
  part would still have to be invented.

### The ISO definition for ITU-R and Ofcom, no red check for NHK/JBA

Trace's reading: NHK/JBA has no red test.

* Good, because it matches the only outside reading of the Japanese text.
* Bad, because a video of full-screen red flashing at equal brightness passes a guideline whose
  first rule names red.

### The WCAG 2.0 formula for all three

A red flash is a change of more than 20 in (R − G − B) × 320, counted when positive.

* Good, because IRIS uses it.
* Bad, because it counts two shades of saturated red, such as #FF0000 and #FF3636, as a red flash;
  WCAG dropped it in 2.2.
* Bad, because it would fail Trace's red videos, which are built around the 0.2 colour threshold.

## More Information

- Evidence with VERIFIED and UNVERIFIED marks: [red flash
  definitions](../research/red-flash-definitions.md).
- Second-hand only: a 2014 IBC paper by Harding's maker reportedly says they use the 0.8 share "in
  the absence of a specific definition". The paper is paywalled and was not read.
- First-hand, found on 2026-12-23: the maker's [explanatory notes of
  2004](https://web.archive.org/web/20050512043123/http://hardingfpa.co.uk:80/documents/explanatory_notes.pdf),
  section 3, ask for a red share of at least 0.8 and a change of at least 20 in (R − G − B) x 1.6 on
  a scale of 0 to 200. Factor and scale match the WCAG 2.0 formula. The notes apply them to the
  "gamma corrected" signal, without saying whether that means encoded or linear values, and WCAG 2.0
  to linear values. The choice stands, because the number of another standard and Trace's test
  videos come before a tool maker's reading.
- The Trace paper contradicts itself on Harding's red analysis (its text excludes orange and purple,
  its Table 5 lists reddish orange and magenta as qualifying) and calls the 0.8 share "likely
  conservative for darker reds".
- Interview trace: [design interview](../design-interview-2026-11-13.md), Q6.

2026-12-07: the draft's Annex C, cited here, is Annex E of the published ISO 9241-391:2016, with
the same red share of 0.8 and the same regions for NTSC and for PAL and HDTV
([ADR 0351](0351-the-iso-rule-set-follows-the-published-2016-text.md)).
