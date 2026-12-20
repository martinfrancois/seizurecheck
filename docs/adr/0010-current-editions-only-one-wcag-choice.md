---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# Current editions only, with one WCAG choice covering 2.0 to 2.2

## Context and Problem Statement

[ADR 0007](0007-definite-verdict-per-standard-and-version.md) promises a verdict per named standard and version.
Standards get revised, and old editions stay in force somewhere:

- ITU-R: the UK delivery rules (DPP012 v2.0) accept a tool that complies with BT.1702-2 or
  BT.1702-3. The editions are -0 (02/2005), -1 (07/2018), -2 (10/2019) and -3 (11/2023).
- WCAG: Section 508 in the US points to WCAG 2.0; the 2024 US rule for state and local government
  (ADA Title II) points to 2.1; EN 301 549 points to 2.1, with a move to 2.2 under way. For SC 2.3.1
  the only difference is the red-flash formula, which an informative note changed in WCAG 2.2 and
  in the WCAG 2.1 editions from 21 September 2023 on.

Which editions should version 1 offer?

## Decision Drivers

* A user held to an edition by law or contract should be able to rely on the verdict.
* Earlier verdicts must stay reproducible when a standard is revised.
* Every selectable rule set has to be built, tested and maintained.
* A measurement its own authors replaced has a known flaw: under the WCAG 2.0 formula two shades of
  saturated red, #FF0000 and #FF3636, count as a red flash.

## Considered Options

* Current editions plus WCAG 2.0 and 2.1 as a seventh choice
* Current editions only, with one WCAG choice covering 2.0 to 2.2
* Every edition found

## Decision Outcome

Chosen option: "Current editions only, with one WCAG choice covering 2.0 to 2.2", because the
binding text of SC 2.3.1 is identical in 2.0, 2.1 and 2.2, the red formula lives in an informative
note, and W3C states that content conforming to WCAG 2.2 also conforms to 2.0 and 2.1. A separate
old-formula choice would mean maintaining a measurement its authors replaced.

One principle comes with it: an old edition stays selectable only when a revision changes the
binding rule. If ITU-R publishes a BT.1702-4 with different limits, the tool adds it and keeps
BT.1702-3. A change to an informative note updates seizurecheck's measurement and gets a decision
record.

Origin: interview decision by martinfrancois, Q20, 2026-11-13. The agent first recommended the
seventh choice (19:05:55 UTC). martinfrancois challenged it
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 19:06:47 UTC):

> Why would you keep the old WCAGs around

The agent agreed its reason was weaker than it sounded and revised the recommendation (19:07:09
UTC). martinfrancois answered "y" (19:08:35 UTC).

### Consequences

* Good, because version 1 has six rule sets to build and test, not seven or more.
* Good, because the WCAG verdict is labelled accurately: "WCAG 2.0, 2.1 and 2.2, Success Criterion
  2.3.1", with the edition "text and red flash definition of WCAG 2.2, not the WCAG 2.0 red
  formula".
* Bad, because a few videos would get a different red result under the old formula, in both
  directions, and someone who wants the exact formula printed in WCAG 2.0 and in the first WCAG 2.1
  edition, of 5 June 2018, does not get it from seizurecheck. The current WCAG 2.1, of 6 May 2025,
  prints the definition seizurecheck uses.
* Bad, because a UK user whose delivery rules name BT.1702-2 gets a BT.1702-3 verdict. -2 already
  has the HDR rule; whether -3 changed any binding limit was not compared clause by clause, and the
  change that implements ITU-R must check it under the principle above.
* Neutral, because the principle means a future revision adds a rule set instead of replacing one.

### Confirmation

The list of standards the CLI accepts has one entry per current edition and one WCAG entry. A change
that adds or replaces an edition must cite this record and say whether the binding rule changed.

## Pros and Cons of the Options

### Current editions plus WCAG 2.0 and 2.1 as a seventh choice

Six current editions, plus a WCAG 2.0/2.1 rule set that differs from 2.2 only in using the old red
formula. Each edition is its own selectable rule set; on a revision the new one is added and the old
one kept. The agent's first recommendation, because laws name those editions.

* Good, because a user can match the exact edition their law names.
* Bad, because it maintains and tests a measurement with a known flaw.

### Current editions only, with one WCAG choice covering 2.0 to 2.2

Six rule sets. The WCAG one is labelled as covering 2.0, 2.1 and 2.2.

* Good, because it matches W3C's own statement that 2.2 conformance covers 2.0 and 2.1.
* Bad, because the exact old red formula is not available.

### Every edition found

BT.1702-0 to -3, the 2006 Japanese text and the others.

* Good, because it is complete.
* Bad, because the older ITU editions differ mainly in lacking HDR rules, and nobody is asked to
  certify against them today.

## More Information

- The legal pages used for the WCAG context are listed in [sources](../research/sources.md); they
  are secondary pages.
- The red formulas: [WCAG digest](../standards/wcag-2-3-1.md) and [red flash
  definitions](../research/red-flash-definitions.md).
- Interview trace: [design interview](../design-interview-2026-11-13.md), Q20.
- WCAG 2.1 editions, read on 2026-12-20 for [the issue on red fails under the WCAG 2.0
  formula](https://github.com/martinfrancois/seizurecheck/issues/432): the edition of 5 June 2018
  prints the (R − G − B) x 320 formula, and those of 21 September 2023 and 6 May 2025 print the
  same Note 3 as WCAG 2.2. So the one WCAG rule set measures red as the current WCAG 2.1 says, and
  a law or contract that names the 2018 edition still points to the old formula. [What a pass does
  not cover](../what-a-pass-does-not-cover.md#red-flashes-under-the-wcag-2-0-formula) gives the
  colours that pass here and fail under it.
