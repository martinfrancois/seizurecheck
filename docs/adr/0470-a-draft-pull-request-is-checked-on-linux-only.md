---
status: accepted
date: 2026-12-23
decision-makers: [martinfrancois, "implementing coding agent, for using the draft state and for how the required checks report"]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# A draft pull request is checked on Linux only

## Context and Problem Statement

A milestone is worked on as one pull request per issue. They land together in one integration pull
request ([ADR 0417](0417-main-has-no-merge-queue-because-a-personal-account-owns-the-repository.md)),
which runs every platform on the combined change. On 2026-12-23 martinfrancois asked that the single
pull requests run the Linux jobs only, because the five macOS runners are the scarcest part of a run.
GitHub can cancel a whole run, but its API has no call that cancels one job. How does such a pull
request skip two platforms, without ever being merged on the Linux result alone?

## Decision Drivers

* A pull request that waits for the integration needs an early result from Linux only.
* Nothing reaches `main` without all three platforms, apart from the exceptions on record.
* The choice must be known when GitHub starts the run.

## Considered Options

* A draft runs its parts on Linux only
* A label that leaves out the two platforms
* Run every platform on every pull request, as before

## Decision Outcome

Chosen option: "A draft runs its parts on Linux only", because GitHub refuses to merge a draft, and
the event that starts a run already says whether the pull request is one.

On a draft, the parts of `ci.yml` run on Linux only. `Check on macos-15` and `Check on windows-2025`
then fail and say that the draft has to be marked ready. Marking it ready starts a new run on every
platform, because the workflow also listens to `ready_for_review`. The rule holds for every draft,
a contributor's too.

A draft of Markdown alone follows
[ADR 0464](0464-a-change-of-markdown-alone-is-checked-on-linux-only.md), so its two other checks pass.

### Consequences

* Good, because each pull request of a milestone takes five parts instead of fifteen.
* Good, because a draft can never be merged on the Linux result alone.
* Bad, because a draft shows two failed checks. Their message says why.
* Bad, because a fault of one platform shows only once the pull request is ready or in the
  integration pull request.

### Confirmation

The test `a_draft_runs_its_parts_on_linux_only` in `xtask/src/main.rs` reads the conditions in
`ci.yml`.

## Pros and Cons of the Options

### A draft runs its parts on Linux only

The matrix of `ci.yml` leaves out the two platforms when the event names a draft.

* Good, because opening a draft needs no second step.
* Good, because GitHub itself blocks the merge.
* Neutral, because someone who wants all platforms on a draft can start the workflow by hand.

### A label that leaves out the two platforms

A maintainer or an agent sets a label, and the matrix reads it.

* Good, because a ready pull request could skip the platforms too.
* Bad, because `gh pr create` sets labels after the pull request is open, so the first run would
  start without the label.
* Bad, because a forgotten label leaves a ready pull request without two platforms.

### Run every platform on every pull request, as before

Fifteen parts run for each push to each pull request.

* Good, because a platform's fault shows at once.
* Bad, because the pull requests of a milestone wait for each other's macOS runners, for results the
  integration produces again.
