---
status: accepted
date: 2026-12-07
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# The generated OpenSpec skills are removed

## Context and Problem Statement

`openspec init` generated six skills into `.agents/skills/` and `.claude/skills/`
([ADR 0002](0002-openspec-changes-with-a-decision-review-step.md)). OpenSpec 2.2.0 adds a seventh,
a router. From 2026-11-12 to 2026-12-07, no agent session invoked one. The project's own
`docs/agents/specification-and-decision-records.md` and the `openspec` CLI cover the same steps.
Should agents use the skills more, or should they go?

## Decision Drivers

* One mechanism per concern: one documented way to propose and archive a change.
* The checked merge of `openspec archive` refuses a MODIFIED block that drops a scenario.
* Fewer generated files to compare on each OpenSpec update.

## Considered Options

* Remove all seven skills
* Keep them and point the workflow at them
* Keep them as they are

## Decision Outcome

Chosen option: "Remove all seven skills", because in a trial of 6 runs per arm, following the skills
cost twice as much as following the docs ($0.19 against $0.093 a run) and took 21% longer, for the
same blind grade (11.67 against 11.83 of 14). The archive skill also led two runs to merge specs
by hand instead of through `openspec archive`.

### Consequences

* Good, because the docs and the CLI are the one way to work with a change.
* Good, because an OpenSpec update no longer brings skill files to review.
* Bad, because a contributor who wants the skills installs them for themselves with
  `openspec init --scope global` (OpenSpec 2.1.0 or later).
* Neutral, because `openspec update` does not put deleted skills back. 2.3.0 reported "No changes:
  skills are up to date" on a worktree without them.

### Confirmation

`.agents/skills/` and `.claude/skills/` hold no `openspec*` folder, and `openspec update` leaves
them so. [Issue 540](https://github.com/martinfrancois/seizurecheck/issues/540) removes them.

## Pros and Cons of the Options

### Remove all seven skills

Delete the skill folders and the sentence in `specification-and-decision-records.md` that offers
them.

* Good, because the trial found no gain from them.
* Bad, because an agent that looks for skills finds none and has to read the docs.

### Keep them and point the workflow at them

Start every agent inside its worktree, so Claude Code loads the skills, and name them in
`default-workflow.md`.

* Good, because the skills would then be found.
* Bad, because the trial gives no reason to: higher cost, same grade, and hand merges.
* Bad, because the archive skill merges the specs itself, around the CLI's checked merge.

### Keep them as they are

Leave the generated skills in the repository, with the workflow and the docs unchanged.

* Bad, because they are a second, unused mechanism that each update has to review.

## More Information

[The OpenSpec research page](../research/openspec-experiments/README.md), section 5, gives the
trial, its prompts and its numbers. 806 of the 852 Claude Code sessions had started outside a
checkout, so Claude Code never loaded the skills. 707 Codex sessions listed them, and none used
one.

[ADR 0354](0354-openspec-verify-is-not-used-and-the-spec-reviewer-stays-the-gate.md) found no use
for the optional verify skill either.
