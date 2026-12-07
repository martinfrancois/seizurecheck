---
status: superseded by [ADR 0295](0295-the-public-repository-requires-the-three-platform-jobs-before-a-merge.md)
date: 2026-11-30
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# One complete check may cover several pull requests while the repository is private

Superseded by [ADR 0295](0295-the-public-repository-requires-the-three-platform-jobs-before-a-merge.md): the rule
ended when the repository became public, and every pull request passes its own complete check
again.

## Context and Problem Statement

A pull request merges after the complete local `ci/run` passed on its final commit, rebased onto
`main`, without waiting for hosted CI
([ADR 0039](0039-review-loop-then-agent-merges.md),
[ADR 0240](0240-run-full-ci-after-archiving-the-specification.md),
[Default workflow](../agents/default-workflow.md#8-review-then-merge)). So every pull request
waits for one complete check on a maintainer's machine, and only one such check can be the final
one at a time: a merge moves `main` and makes every other check that is under way a check of an
old base.

[Issue 323 about the wait between a finished change and its verified merge](https://github.com/martinfrancois/seizurecheck/issues/323)
measured one complete check at 38 minutes with a warm build on 12 processors. With several
approved pull requests, each waits for the checks of all the ones before it. One way out
changes what a pass proves, so the issue put it to martinfrancois: one complete check for several
approved pull requests. May several pull requests share one complete check?

## Decision Drivers

* After the pull requests of one check have merged, `main` has the tree that passed, or whoever
  merged knows that it does not and checks `main`.
* Whoever reads the history later can tell what was checked and what was not.
* The wait of an approved pull request should not grow with the number of pull requests before
  it.
* Once the repository is public, outside contributors open pull requests, and hosted CI checks
  each pull request on its own without the maintainer's machine.

## Considered Options

* One complete check per pull request, always
* One complete check for several approved pull requests while the repository is private
* One complete check for several approved pull requests, also after publication

## Decision Outcome

Chosen option: "One complete check for several approved pull requests while the repository is
private", because martinfrancois allowed it for the private phase and ruled it out from publication
on. His decision, in point 6 of the issue as he edited it on 2026-11-30: "I allow it while the
repository is private. It ends when the repository is public: the publication pull request
removes the rule."

The rule, what a pass of such a check proves and the steps that keep the proof exact were in
`docs/agents/default-workflow.md`, and only there, until the publication pull request removed
them. One consequence the steps cannot remove: a fault that one pull request of the
group adds and a later one hides stays unseen.

This narrows ADR 0240 for the private phase: the complete `ci/run` may pass on a combined
branch of several pull requests, not on the final commit of each.

The end condition: the rule ends the moment the repository is public. The pull request that
prepares publication removes the section from `docs/agents/default-workflow.md` and the sentences
that point to it, so the repository is published without the rule. From then on every pull
request passes its own complete check on its final commit, and this record stays as the history
of the private phase.

### Consequences

* Good, because approved pull requests that are ready together wait for one check, not for one
  each.
* Good, because the compared trees make the claim exact: when all of them have merged, `main`
  has the checked tree, or the merging stopped.
* Bad, because `main` holds commits that were never checked on their own. `git bisect` can land
  on a commit that fails for a reason a later pull request of the same group fixed.
* Bad, because merging can stop halfway, when a push is rejected, a merge fails or `main` moved
  under a merge. `main` then already holds a tree nobody checked, and only a complete check of
  `main` as it is says whether it passes.
* Bad, because a revert of one of these pull requests needs a complete check of its own before
  anyone relies on it.
* Bad, because a failed check says only that the combined tree fails. Finding the pull request
  takes further checks, alone or by halves.
* Neutral, because a pull request whose commit does not apply to the ones before it is left out
  and checked alone, as before.

### Confirmation

`gh repo view --json visibility` says whether the rule can still apply: it applies only while
the answer is `PRIVATE`. While it applies, the section "One complete check for several pull
requests" is in `docs/agents/default-workflow.md`. After every pull request of one check has
merged, `git fetch` and `git rev-parse 'origin/main^{tree}'` print the tree of the branch that
passed.

## Pros and Cons of the Options

### One complete check per pull request, always

Every pull request is rebased onto `main` and passes the complete check alone before it merges,
as the workflow said until now.

* Good, because every commit on `main` passed every check.
* Bad, because the wait of an approved pull request grows with every pull request before it:
  three ready pull requests take three complete checks one after the other.

### One complete check for several approved pull requests while the repository is private

One check covers a combined branch of the ready pull requests, with the tree comparisons above,
until the repository is public.

* Good, because the pull requests that are ready together merge after one check.
* Good, because it ends before outside contributors and required hosted checks arrive.
* Bad, because the commits in between are not checked one by one.

### One complete check for several approved pull requests, also after publication

The same rule with no end.

* Good, because the shorter wait stays.
* Bad, because martinfrancois ruled it out for the public repository.
* Bad, because outside contributors and anyone who bisects the public history would meet commits
  that were never checked on their own.
