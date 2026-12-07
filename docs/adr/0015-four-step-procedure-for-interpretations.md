---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# Every interpretation is decided by a four-step procedure

Narrowed by [ADR 0256](0256-evidence-backed-reference-acceptance.md): a demonstrably inconsistent reference answer cannot override reproducible source evidence.

## Context and Problem Statement

[ADR 0014](0014-fill-gaps-with-named-interpretations.md) fills each gap in a standard with a named interpretation.
About a dozen were expected: slow brightness changes, camera motion and film grain, how clear a
stripe must be, flashing longer than 5 seconds and others. Most are narrow technical choices. The
agent first proposed bringing contested ones to martinfrancois (18:48:43 UTC). He
rejected the premise ([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made),
18:50:38 UTC):

> Would I really be able to judge that? Is there no way to make them unambiguous and fact based as
> much as possible

How does any interpretation get decided, by anyone, now or later?

## Decision Drivers

* Two people applying the procedure to the same gap should reach the same answer.
* Published, testable sources rank above anyone's judgement.
* The tool exists to protect people, but a tool that fails every camera pan is useless.
* martinfrancois should not have to rule on technical values.

## Considered Options

* The four steps as written
* The four steps, but lean lenient in step 3
* Fixed source order, contested cases go to martinfrancois
* Every interpretation as its own question to martinfrancois
* The agent decides all, martinfrancois reviews the records afterwards

## Decision Outcome

Chosen option: "The four steps as written", because it replaces judgement with a procedure anyone
can repeat, and where evidence runs out it leans strict within the bounds of harmless footage.

The procedure:

1. **A published source decides**, in this order: another standard's number for the same thing; what
   Trace's test videos expect; what a broadcaster or tool maker has published; the peer-reviewed
   science. The first that answers the gap wins.
2. **If nothing is published, measure.** Run each candidate value over the reference set and count
   how many verdicts change. If none changes, take the stricter value.
3. **If verdicts do change, take the strictest value that still gets every video in the reference
   set right.** Strict because the tool exists to protect people; bounded by harmless footage
   because a tool that fails every camera pan is useless.
4. **Show what is left.** If a gap still affects a verdict, the report says so on that video, for
   example "fails under our reading of rule X, would pass under the lenient reading", and the
   decision record lists the measurements. The open point may be put to the rule's authors, such as
   the Trace authors, once the repository is public and martinfrancois agrees.

The reference set has three parts: the test videos with a known expected result (Trace's and
seizurecheck's own), real broadcasts known to have failed, and ordinary footage known to be harmless
(camera pans, film grain, distant fireworks, scrolling credits). Where each part is stored:
[ADR 0031](0031-reference-set-storage.md).

Origin: interview decision by martinfrancois, Q14 as revised, 2026-11-13. His answer
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 18:51:14 UTC):

> 1

This was the agent's recommendation. The rule on contacting the rule's authors comes from the
agent's step 4 text and its summary at 19:19:45 UTC ("Contact with the Trace authors happens only
after the repo is public and only when you say so"), which martinfrancois approved with "go ahead"
(19:24:21 UTC).

### Consequences

* Good, because martinfrancois judges no technical values; every interpretation ends in a decision
  record with its source or its measurements.
* Good, because a later maintainer can rerun step 2 or 3 when the reference set grows, and the
  record shows what would change.
* Bad, because steps 2 and 3 need a reference set with harmless real footage before any such
  interpretation can be settled; until then those interpretations stay open.
* Bad, because "strictest value that gets the set right" depends on what the set holds. A set with
  little harmless footage gives values that are too strict.
* Neutral, because [ADR 0008](0008-standards-text-decides-over-harding.md) follows from step 1: a tool maker's
  reading is a source only where the text is silent.

### Confirmation

Every interpretation record names the step that decided it and either the source (step 1) or the
measurements (steps 2 and 3). The decision review in each OpenSpec change ([ADR
0002](0002-openspec-changes-with-a-decision-review-step.md)) checks this. A verdict that depends on
an open gap carries the step 4 note in the JSON result and the HTML report.

## Pros and Cons of the Options

### The four steps as written

The procedure above.

* Good, because it is repeatable and puts evidence first.
* Bad, because steps 2 and 3 cost measurement runs over the reference set.

### The four steps, but lean lenient in step 3

Take the most lenient value that still catches every known failure.

* Good, because it gives fewer false alarms.
* Bad, because it gives more risk of passing something harmful.

### Fixed source order, contested cases go to martinfrancois

The first version of Q14 (18:48:43 UTC): the same source order with a fifth step, "the more cautious
reading", and martinfrancois deciding where two sources disagree or nothing is published.

* Good, because martinfrancois keeps control of contested cases.
* Bad, because martinfrancois would judge technical values he has no basis to judge, which is what
  he rejected.

### Every interpretation as its own question to martinfrancois

About a dozen more questions, many on things like a brightness change spread over three frames.

* Good, because martinfrancois has full control.
* Bad, because the same objection applies, and each answer would rest on taste.

### The agent decides all, martinfrancois reviews the records afterwards

The fastest option.

* Good, because nothing waits.
* Bad, because the contested ones, which the tool will be judged on, would be settled by one agent's
  judgement with no repeatable rule.

## More Information

- The gaps found so far and the step 1 source for each: [flash measurement
  details](../research/flash-measurement-details.md), [pattern
  hazards](../research/pattern-hazards.md), and the "What the text leaves undefined" table in each
  digest under `docs/standards/`.
- The agent expected three to five contested cases (18:48:43 UTC): how clear a stripe must be to
  count, how camera motion and film grain are kept from counting as flashes, and whether flashing
  longer than 5 seconds fails a video. The last is recorded as provisional in
  [ADR 0035](0035-extended-flashing-is-a-warning.md).
- "Reference set" and "Interpretation" are defined in `CONTEXT.md`.
- Interview trace: [design interview](../design-interview-2026-11-13.md), Q14.
