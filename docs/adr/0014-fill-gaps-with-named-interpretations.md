---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# Gaps in a standard are filled by named, documented interpretations

## Context and Problem Statement

Several standards ban something without saying how to measure it. Examples given when the question
was asked (18:14:55 UTC):

- ITU-R, Ofcom and NHK/JBA call a flash to or from "saturated red" harmful but never define
  saturated red. ISO and WCAG 2.2 do.
- Every pattern rule says stripes must be "clearly discernible", and none says how clear.
- NHK/JBA says patterns must not fill "most of the screen" and gives no percentage.

A machine needs a number to return pass or fail. What does seizurecheck do where a standard gives none?

## Decision Drivers

* The verdict stays definite ([ADR 0007](0007-definite-verdict-per-standard-and-version.md)).
* A reader of a report must be able to see when a verdict depends on seizurecheck's own reading.
* Harding FPA also fills these gaps, but most of its current readings are unpublished. Its maker
  published some in 2004, among them a red rule
  ([ADR 0016](0016-iso-red-flash-definition-for-broadcast-standards.md)).

## Considered Options

* Named, written-down interpretation per gap
* Check only what the text gives numbers for
* A third result, "undetermined"

## Decision Outcome

Chosen option: "Named, written-down interpretation per gap", because it is the only option that
keeps the definite verdict, and unlike most of Harding's current readings, seizurecheck's are public,
versioned with the analysis and visible in every report.

Each interpretation has an identifier and a decision record saying what was chosen and why. The
report lists the interpretations a verdict relied on and marks a fail that exists only because of
one. How each interpretation is chosen is set by [ADR 0015](0015-four-step-procedure-for-interpretations.md).

Origin: interview decision by martinfrancois, Q5, 2026-11-13. His answer
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 18:16:34 UTC):

> 1

This was the agent's recommendation. The agent also said it would bring each interpretation to
martinfrancois as its own decision; Q14 replaced that plan with the four-step procedure.

### Consequences

* Good, because every verdict is pass or fail, and the reason for a borderline fail is visible.
* Good, because each interpretation can be reviewed and reversed through its record.
* Bad, because seizurecheck makes readings that the rule's authors did not make, and a broadcaster may
  read a rule differently. The report shows when a fail rests on an interpretation alone.
* Bad, because every interpretation is a record, a requirement and tests to maintain.

### Confirmation

Each interpretation is a requirement in `openspec/specs/` that names its decision record. The JSON
result lists, per verdict, the identifiers of the interpretations it relied on, and the report tests
check that a fail which rests only on an interpretation is marked as such.

## Pros and Cons of the Options

### Named, written-down interpretation per gap

The verdict stays pass or fail. Each interpretation has an identifier and a short document, for
example "ITU-R red flash uses the ISO definition, because the Trace test videos expect that".

* Good, because the verdict stays definite and the reading is public.
* Bad, because seizurecheck takes responsibility for each reading.

### Check only what the text gives numbers for

Red flashes under ITU-R, Ofcom and NHK/JBA, and NHK/JBA patterns, show as "not checked".

* Good, because nothing is invented.
* Bad, because a video full of red flashes passes Ofcom.

### A third result, "undetermined"

Wherever the outcome depends on a gap, the tool declines to give pass or fail.

* Good, because it is honest about the gap.
* Bad, because it hands the decision back to the user, martinfrancois's complaint about IRIS.

## More Information

The first interpretation decided this way: [ADR 0016](0016-iso-red-flash-definition-for-broadcast-standards.md).
"Interpretation" is defined in `CONTEXT.md`. Interview trace: [design
interview](../design-interview-2026-11-13.md), Q5.
