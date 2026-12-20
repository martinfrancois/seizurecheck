---
status: accepted
date: 2026-12-23
decision-makers: [martinfrancois]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# The hosted checks are the merge gate, and checks run locally before a push

## Context and Problem Statement

The default workflow asked for the complete local `ci/run` on a pull request's final commit and
the three required checks of `ci.yml` on GitHub before a merge
([ADR 0295](0295-the-public-repository-requires-the-three-platform-jobs-before-a-merge.md)). An
integration pull request ([ADR 0417](0417-main-has-no-merge-queue-because-a-personal-account-owns-the-repository.md))
ran `ci/run` once more on the stack before it was pushed, and the hosted jobs then ran the three
required checks on Linux, macOS and Windows.
While the 0.3.0 release was prepared, agents ran the complete check locally on commits that GitHub
had already passed or was about to check. Which checks must pass before a merge?

## Decision Drivers

* A merged change must pass the three required checks, which only the hosted jobs run.
* The maintainer's machine is shared by several agents and should not repeat work that CI does.
* A failure should be found and fixed before a push, where it is cheapest.

## Considered Options

* The hosted checks are the gate, and checks run locally before a push
* Keep the complete local `ci/run` on the final commit as well

## Decision Outcome

Chosen option: "The hosted checks are the gate, and checks run locally before a push", because
the hosted jobs already check the final commit on all three platforms.

Run focused checks on each change locally, and review it with an independent model until the review
agrees. What it needs from GitHub then depends on how it lands:

* A pull request that is merged on its own needs all three required checks on its final commit.
* A pull request that lands through the integration of a milestone stays a draft and needs
  `Check on ubuntu-24.04`. [ADR 0470](0470-a-draft-pull-request-is-checked-on-linux-only.md) keeps
  the other two platforms off a draft.

The integration pull request answers for the changes together and for macOS and Windows. The
independent model reviews what the integration itself changes, such as conflict resolutions and
pinned results. The complete local `ci/run` runs once on the final combined commit, all three
required checks pass on it, and [Releasing](../releasing.md#cut-a-release) names what a release needs
besides. Private broadcasts still need a local run.

martinfrancois decided on 2026-12-20 that the hosted checks are the gate, and on 2026-12-23 that a
milestone's single pull requests run on Linux only.

Outside a milestone, the first push of a combined branch needs no local check of the stack. If a
hosted check fails, fix the cause and repeat the affected checks locally until they pass before
pushing again. ADR 0416 still decides who may merge.

### Consequences

* Good, because each pull request gets focused feedback, and five parts instead of fifteen.
* Good, because one local run and one run on each platform test how the changes work together.
* Bad, because a fault of macOS or Windows shows only in the integration pull request, where it has
  to be traced to its change.

### Confirmation

Check the focused test results and the Linux check on each original commit. Check the integration
pull request for the review, a complete local run and the three required checks on its final commit.

## Pros and Cons of the Options

### The hosted checks are the gate, and checks run locally before a push

Each change gets focused local tests before a push. A milestone also gets a complete
local run after the changes have been combined and reviewed.

* Good, because a milestone no longer repeats every local check for every change.
* Bad, because the hosted queue can delay a merge.

### Keep the complete local `ci/run` on the final commit as well

The rule before this decision: the complete local `ci/run` and the three hosted checks both pass
on the final commit, and a stack runs `ci/run` locally before it is pushed.

* Good, because a failure in a stack shows before the push.
* Bad, because it repeats checks that the hosted jobs run anyway, on a machine shared by agents.
* Bad, because martinfrancois decided against it.
