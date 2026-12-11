---
status: accepted
date: 2026-11-30
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers]
---

# An issue shows its state through its status field

Narrowed by [ADR 0372](0372-a-workflow-corrects-the-issue-status-where-the-rules-leave-one-choice.md):
a workflow runs the audit and sets the status itself where the rules leave one choice.

Narrowed by [ADR 0388](0388-todo-and-contributor-eligibility.md), which separates readiness to start from eligibility for outside contributions.

## Context and Problem Statement

The repository had 40 open issues with three labels between them: `bug`, `enhancement` and
`documentation`. To learn whether an issue could start, what it waited for or how much it
mattered, a person or a coding agent had to read the issue, its comments and often the code.
Agents did that again in every session. How does an issue show at a glance where it stands, and
how does that stay true while several agents and people work on the issues?

## Decision Drivers

* martinfrancois wants to see the state and the priority of an issue without opening it.
* The state must stay true while agents work, with as little work by hand as possible.
* It must work for a contributor whose account may not label or assign.
* GitHub offers a status on the issue itself, with Backlog, Todo, In progress, In review and the
  closed states Done, Not planned and Duplicate. Its API describes the feature as in public
  preview.

## Considered Options

* The issue's own status field, with labels for everything else
* Labels for everything, the status included
* A project board

## Decision Outcome

Chosen option: "The issue's own status field, with labels for everything else", because
martinfrancois asked for it: the status belongs to the issue and needs no board.

* The status is GitHub's status field: Backlog, Todo, In progress, In review. No label and no
  project board repeats it.
* Every open issue has exactly one kind label, one priority label and one size label.
* An issue that cannot start has `blocked`, the status Backlog and a label for each thing it
  waits for. A wait for another issue of the repository uses GitHub's "blocked by" relationship.
* Whoever works on an issue moves it at the moment each step happens and is assigned while doing
  so. A coding agent assigns the account it acts as. An account without the rights says in a
  comment that it works on the issue.
* `ci/issue.sh` does those steps, and `ci/issue.sh audit` lists every open issue that breaks a
  rule.

[Issues: status, labels and triage](../agents/issue-triage.md) holds the rules in full.

### Consequences

* Good, because an issue's status and labels answer whether it is ready, taken or waiting, and
  for what.
* Good, because one command per step keeps the status, the assignee, `help wanted` and
  `good first issue` in step.
* Bad, because the status field is in public preview. If GitHub changes or removes it,
  `ci/issue.sh` and the page need a change, and the labels alone no longer say what is taken.
* Bad, because nothing runs the audit by itself while the repository is private, so the state
  is only as true as the last person or agent left it.
  [The issue about a workflow that runs the
  audit](https://github.com/martinfrancois/seizurecheck/issues/318) covers that once hosted runs are
  free.

### Confirmation

`ci/issue.sh audit` reports nothing. `ci/check.sh` lints the script with `shellcheck`.

## Pros and Cons of the Options

### The issue's own status field, with labels for everything else

Set the status GitHub keeps on each issue, and use labels for the kind, the priority, the size and
the reason an issue waits.

* Good, because the status is one value by construction, where status labels can pile up.
* Good, because closing an issue sets its closed status without a second step.
* Bad, because the command-line client has no command for it yet, so the script calls the API.

### Labels for everything, the status included

Add one label per status, such as `status: in progress`, beside the other labels.

* Good, because every account that may label can set it, and every tool reads labels.
* Bad, because two status labels can sit on one issue, and a closed issue keeps its last one.

### A project board

Add every issue to a GitHub project and keep the status in the project's own field.

* Good, because a board has built-in automations for added, closed and merged items.
* Bad, because it is a second place beside the issue, and it needs a token scope of its own.
