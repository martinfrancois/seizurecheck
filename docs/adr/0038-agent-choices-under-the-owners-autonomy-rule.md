---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Agents decide alone what is easy to change or clear, and record it as their choice

## Context and Problem Statement

After the interview, coding agents build seizurecheck while martinfrancois is away. Many choices come up that
the interview did not settle: crate layout, boundaries at exact values, report styling and more.
Waiting for martinfrancois on each would stop the work; deciding silently would hide choices he may
want to reverse. How do agents handle a choice martinfrancois has not made?

## Decision Drivers

* Work should continue while martinfrancois is away.
* martinfrancois must be able to find and reverse every choice made without him.
* A later reader must never mistake an agent's choice for martinfrancois's.

## Considered Options

* Decide and report later what is easy to change or what the agent is 80% sure of; ask at the end
  otherwise
* Ask martinfrancois about every open choice before acting
* Decide everything and report nothing separately

## Decision Outcome

Chosen option: "Decide and report later what is easy to change or what the agent is 80% sure of; ask
at the end otherwise", because martinfrancois set this rule.

Origin: martinfrancois's instruction at the end of the interview
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 2026-11-13 19:24:21 UTC,
part of a longer message):

> [...] work autonomously as much as you can and if you need me ask me at the end or decide and tell
> me later if it's something we could always change easily or you're 80%+ sure you know what I'd
> do. Continue until you're done with our goal.

How agents apply it in this repository:

- A choice made under this rule is recorded as the agent's: `decision-makers` names the implementing
  coding agent and this rule, and `informed` names martinfrancois.
- The record says what martinfrancois was told and whether he confirmed it. An assumption announced
  with "say so if any is wrong" and answered only by a general go-ahead is recorded as announced,
  not as confirmed.
- Choices martinfrancois should review are listed for him at the end of the work.
- A choice that is hard to change and where the agent is less than 80% sure waits for
  martinfrancois.

### Consequences

* Good, because work continued and every agent choice has a record martinfrancois can supersede.
* Bad, because martinfrancois has a list of choices to review after the fact.
* Bad, because "80% sure" is the agent's own estimate; the record's reasoning is the only check.

### Confirmation

Records of agent choices name the implementing coding agent in `decision-makers`. The final report
of each piece of autonomous work lists them. Reviewers check that no record presents an agent choice
as martinfrancois's decision.

## Pros and Cons of the Options

### Decide and report later what is easy to change or what the agent is 80% sure of; ask at the end otherwise

martinfrancois's rule as quoted above, applied as listed.

* Good, because work goes on and choices stay visible.
* Bad, because some choices may need undoing.

### Ask martinfrancois about every open choice before acting

Agents stop at every choice the interview did not settle and wait for martinfrancois.

* Good, because martinfrancois controls every choice.
* Bad, because work stops while he is away.

### Decide everything and report nothing separately

Agents decide every open choice and record it like any other decision, without marking it as theirs.

* Good, because it is the fastest.
* Bad, because martinfrancois cannot tell which choices were his.

## More Information

Records made under this rule include [ADR 0008](0008-standards-text-decides-over-harding.md),
[ADR 0017](0017-each-rule-set-keeps-its-own-boundaries.md), [ADR 0035](0035-extended-flashing-is-a-warning.md),
[ADR 0036](0036-analyse-the-whole-frame.md), [ADR 0028](0028-html-report-follows-the-owners-ui-standards.md) and [ADR
0006](0006-start-the-workspace-with-a-core-library-and-a-command-line-crate.md). The same message
set the review and merge rule ([ADR 0039](0039-review-loop-then-agent-merges.md)). Earlier, at 18:33:41 UTC,
martinfrancois also let agents use subagents and pick their model by task complexity.
