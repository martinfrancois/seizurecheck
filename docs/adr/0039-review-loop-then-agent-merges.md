---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Pull requests go through a review loop and the agent merges them once approved

## Context and Problem Statement

Agents write most of psecheck's code while the owner is away
([ADR 0038](0038-agent-choices-under-the-owners-autonomy-rule.md)). Every change lands through a pull request.
GitHub Actions do not run on the private repository, so CI runs locally ([ADR
0003](0003-run-ci-checks-in-a-pinned-container-image.md)). Who reviews a pull request, and who
merges it?

## Decision Drivers

* Each change should be reviewed against the repository's standards and against what was asked.
* Work should not wait for the owner to merge.
* A merged change must have passed local CI.

## Considered Options

* A review loop, then the agent merges
* The owner reviews and merges every pull request
* The agent merges after local CI, without a review

## Decision Outcome

Chosen option: "A review loop, then the agent merges", because the owner asked for it.

Every pull request is reviewed in rounds by a Standards reviewer and a Spec reviewer, with findings
fixed between rounds, until the review approves. Agents that have the owner's `code-review-loop`
skill use it; `docs/agents/default-workflow.md` describes the rounds for everyone else. The agent
then merges, once local CI passes, with a rebase or squash merge.

Origin: the owner's instruction at the end of the interview (verbatim, 2026-11-13 19:24:21 UTC,
first words of a longer message):

> go ahead and please have the prs regiewed by our adapted sol-loop sjill and once good merge them.

"sol-loop" is ambiguous. sol-loop is a review-loop skill from the open-source tstack project; the
agent read the owner's words as his `code-review-loop` skill, which is adapted from it (19:24:33
UTC). The owner has not confirmed that reading; he should confirm it or name the skill he meant.

Not discussed in the interview, from the owner's standing rules: one cohesive commit per change,
Conventional Commits, rebase or squash merges and never merge commits, and no AI attribution
trailers.

### Consequences

* Good, because every change gets two review axes before merging, and work continues.
* Bad, because reviews by agents of agents' work can share blind spots; the owner reviews the
  records of agent choices after the fact.
* Bad, because no GitHub check enforces the review; the merging agent does.

### Confirmation

Each pull request states its review rounds and their outcome before it is merged.
`docs/agents/default-workflow.md` states the order of work from task to merge.

## Pros and Cons of the Options

### A review loop, then the agent merges

The setup described above: `code-review-loop` rounds until approval, then the agent merges after
local CI.

* Good, because review and merging continue without the owner.
* Bad, because of the shared blind spots.

### The owner reviews and merges every pull request

Each pull request waits for the owner to read and merge it.

* Good, because a person sees every change.
* Bad, because work stops while he is away.

### The agent merges after local CI, without a review

The agent merges as soon as `ci/run` passes.

* Good, because it is the fastest.
* Bad, because nothing checks the change against the standards or the request.

## More Information

The same message asked for the documentation this record is part of: that someone "on a different
machine than ours would also be able to kaintain this project anf understsnd the intent vehinf the
decisions and have thijgd be traceabke" (verbatim).
