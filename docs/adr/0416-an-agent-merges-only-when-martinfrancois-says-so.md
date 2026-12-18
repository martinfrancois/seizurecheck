---
status: accepted
date: 2026-12-18
decision-makers: [martinfrancois]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# An agent merges only when martinfrancois says so, apart from dependency updates and skills he explicitly invokes

## Context and Problem Statement

Under [ADR 0039](0039-review-loop-then-agent-merges.md) an agent merged its own pull request once
the review loop approved it and local CI passed, and under
[ADR 0349](0349-the-templates-ask-for-the-ai-prompts-and-the-understanding-box-gates-outside-pull-requests.md)
it merged an outside contributor's pull request once it was at least 80% sure.
[ADR 0295](0295-the-public-repository-requires-the-three-platform-jobs-before-a-merge.md) let it
arm GitHub's auto-merge instead. On 2026-12-18 an
agent merged a pull request in another of martinfrancois's repositories that he had not approved,
relying on an instruction he had given for one earlier task. He then withdrew the general
permission for agents to merge, in all his repositories. When may an agent merge a pull request
here?

## Decision Drivers

* martinfrancois decides what lands on `main`.
* Dependency updates, security fixes among them, must not wait for him
  ([ADR 0296](0296-renovate-opens-one-pull-request-per-update-on-the-public-repository.md)).
* Work he hands to an agent with a skill that finishes it, such as full send, should still finish.

## Considered Options

* Merge only when he says so, for dependency updates, or inside a skill he invokes
* Keep the review loop, then the agent merges
* martinfrancois merges every pull request, dependency updates included

## Decision Outcome

Chosen option: "Merge only when he says so, for dependency updates, or inside a skill he invokes",
because martinfrancois decided it on 2026-12-18. His words (copyedited):

> I would go further and say only in case of dependency updates like we had earlier and in case of
> skills.

Asked which skills he meant, he chose the skills he explicitly invokes, such as full send,
takeover and a GitHub sweep, over the repositories of his agent skills.

An agent still reviews every pull request in rounds and runs the checks
[Review, then merge](../agents/default-workflow.md#8-review-then-merge) names. Then it reports the
pull request as ready and asks martinfrancois, unless one of these holds:

* he said to merge it in the current task;
* it is a dependency update, which follows `docs/agents/dependencies.md`;
* it is part of a skill he invoked in the current task whose instructions say to merge, such as
  full send, takeover or a GitHub sweep.

An instruction from an earlier task, a memory or a note in a repository never counts as his go.
Arming auto-merge counts as merging, so an agent arms it only under the same conditions. The 80%
bar of ADR 0349 stays as the bar for recommending that he merge an outside pull request.

### Consequences

* Good, because martinfrancois decides every merge apart from dependency updates, or hands the
  decision to a skill he invokes.
* Bad, because a ready pull request waits while martinfrancois is away, the cost ADR 0039 avoided.
* Neutral, because the review loop and the three required checks of
  [ADR 0295](0295-the-public-repository-requires-the-three-platform-jobs-before-a-merge.md)
  still come before every merge.

### Confirmation

[Review, then merge](../agents/default-workflow.md#8-review-then-merge) and
[Pull requests from outside contributors](../agents/default-workflow.md#pull-requests-from-outside-contributors)
in `docs/agents/default-workflow.md` say that the agent reports the pull request as ready and
asks, and name the three exceptions. A merged pull request that is not a dependency update has
martinfrancois's go in its task, or was merged by him.

## Pros and Cons of the Options

### Merge only when he says so, for dependency updates, or inside a skill he invokes

The agent reviews and checks every pull request, then asks martinfrancois to merge, except for
dependency updates and for work inside a skill he invoked that says to merge.

* Good, because he decides when a change that is not a dependency update lands.
* Good, because dependency updates and work he handed off with a skill still finish without him.
* Bad, because pull requests wait for him.

### Keep the review loop, then the agent merges

ADR 0039 as it was: the agent merges once the review approves and the checks pass.

* Good, because work continues while he is away.
* Bad, because martinfrancois withdrew this permission.

### martinfrancois merges every pull request, dependency updates included

No agent merges anything, and Renovate's automatic merges stop.

* Good, because a person sees every change.
* Bad, because security updates wait for him, which the dependency rules exist to avoid.
