---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# Regular patterns are checked in version 1

## Context and Problem Statement

Stripes, checks or rows of dots can provoke a seizure without any flashing. ITU-R BT.1702-3 has a
pattern guideline whose numbers sit in an informative attachment; Ofcom Annex 1 has a pattern rule
with numbers; the ISO 9241-391 draft has a pattern recommendation ("should") in clause 5.3.1;
NHK/JBA asks only that patterns not fill "most of the screen". WCAG 2.3.1 and the Trace 2024
proposal cover flashes only.

Facts given when the question was asked (17:43:48 UTC):

- A full ITU-R, Ofcom or ISO (provisional) verdict needs both checks. With flashes only, the honest
  report line is "Flashing: pass. Regular patterns: not assessed."
- Trace has test videos for flashes; nobody has published a pattern test video.
- The rules depend on stripes being "clearly discernible", which no standard defines in measurable
  terms.

Does version 1 check regular patterns, or only flashes?

## Decision Drivers

* The verdict per standard should cover the whole standard
  ([ADR 0007](0007-definite-verdict-per-standard-and-version.md)).
* martinfrancois wants the tool to work with any kind of content.
* Every rule the tool claims to check needs test evidence ([ADR 0019](0019-go-public-bar.md)).

## Considered Options

* Flashes only in version 1, patterns next release
* Flashes and patterns in version 1
* Flashes as verdicts, patterns as a warning only

## Decision Outcome

Chosen option: "Flashes and patterns in version 1", because martinfrancois wants the tool as
complete as it can be, against the agent's recommendation.

Origin: interview decision by martinfrancois, Q3, 2026-11-13. His answer was the last sentence of a
longer message ([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 18:01:23
UTC):

> Q3 I would aim to be as complete as we can

The agent had recommended flashes only, because "the claim we agreed on is a verdict backed by
published test results, and for patterns that evidence does not exist yet".

### Consequences

* Good, because ITU-R, Ofcom, ISO and NHK/JBA verdicts cover the pattern rule from the first
  release.
* Good, because seizurecheck's generated pattern tests will be the first public ones; Trace has none,
  and IRIS ships two still images and has its pattern check switched off by default.
* Bad, because the pattern half ships with test evidence seizurecheck had to create alone.
* Bad, because several pattern measures have no published value: how regular a pattern must be to
  count, how its area is measured, and the viewing distance that turns stripes on screen into
  stripes per degree. Those go to step 2 of [ADR 0015](0015-four-step-procedure-for-interpretations.md); the
  viewing distance default is in [ADR 0022](0022-pattern-viewing-distance-default.md).
* Neutral, because the three written pattern rules differ: for a stationary pattern ISO needs more
  than 8 stripe pairs and Ofcom and ITU-R more than 5; ISO has a 0.5 s minimum and Ofcom none. Each
  rule set keeps its own numbers ([ADR 0017](0017-each-rule-set-keeps-its-own-boundaries.md)).

### Confirmation

The spec areas for ITU-R, Ofcom, ISO and NHK/JBA in `openspec/specs/` each contain the pattern rule
as requirements. The generated threshold tests include pattern videos just above and just below each
pattern limit, and the go-public bar requires them to pass.

## Pros and Cons of the Options

### Flashes only in version 1, patterns next release

Each verdict states its scope ("Regular patterns: not assessed"). Patterns follow as the next
release, together with self-generated test videos. The agent's recommendation.

* Good, because every version 1 verdict would rest on published test material.
* Bad, because no ITU-R, Ofcom, ISO or NHK/JBA verdict would cover the whole standard.

### Flashes and patterns in version 1

Full verdicts from the start, with the pattern half resting on test evidence seizurecheck generates.

* Good, because verdicts are complete.
* Bad, because more work happens before version 1, and the pattern rules have more open points than
  the flash rules.

### Flashes as verdicts, patterns as a warning only

A detector runs and reports "possible regular pattern at 00:01:12" without a pass or fail.

* Good, because it gives users a hint without claiming more than the evidence supports.
* Bad, because it hands the decision back to the user, martinfrancois's complaint about IRIS.

## More Information

- What the science and the tools say about patterns: [pattern
  hazards](../research/pattern-hazards.md).
- The pattern rules side by side: [Ofcom](../standards/ofcom-annex-1-2017.md),
  [ITU-R](../standards/itu-r-bt-1702-3.md), [ISO](../standards/iso-9241-391-2016.md),
  [NHK/JBA](../standards/nhk-jba-2020.md).
- The same message from martinfrancois also set the longevity goal ([ADR
  0034](0034-longevity-measures.md)) and asked to keep the standards texts out of the repository,
  because they may not be shared ([ADR 0011](0011-standards-texts-stay-out-of-the-repository.md)).
- Interview trace: [design interview](../design-interview-2026-11-13.md), Q3.
