---
status: accepted
date: 2026-12-02
decision-makers: [martinfrancois, "implementing coding agent, for calling the shared workflows at their latest release with the inputs of martinfrancois's other public repositories"]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Contributors claim an issue with /take through the shared claim workflows

Narrowed by [ADR 0388](0388-todo-and-contributor-eligibility.md), which separates readiness to start from eligibility for outside contributions.
Narrowed by [ADR 0399](0399-volunteering-during-triage.md), which allows assignment during triage when someone has already volunteered.
Narrowed by [ADR 0400](0400-count-only-issues-without-an-open-pr.md), which excludes issues with a matching open pull request from the limit.
Narrowed by [ADR 0738](0738-contributors-can-claim-any-number-of-issues.md), which removes the per-contributor issue claim limit.

## Context and Problem Statement

On the public repository, outside contributors pick issues to work on. Two people who start on
the same issue waste one person's work, and a pull request for an issue nobody agreed to costs
its author time that martinfrancois may not be able to repay with a merge. His other
public repositories solve this with one flow: a contributor comments `/take` on an issue and a bot
assigns it at once, each person holds at most 3 issues, a holder without a pull request is
reminded after 14 days and unassigned 7 days later, and a pull request that collides with
someone else's claim is flagged. The logic lives once in reusable workflows in the public
repository [martinfrancois/.github](https://github.com/martinfrancois/.github), and each
repository keeps three short callers. The first draft of the publication asked contributors to
comment and wait until the maintainer assigned them by hand. How does a contributor claim an issue
here?

## Decision Drivers

* No two people work on the same issue, and nobody opens a pull request for an issue they don't
  hold.
* A claim gets its answer at once, without waiting for the maintainer.
* A claim that goes quiet returns to the pool without the maintainer chasing it.
* One mechanism for martinfrancois across his public repositories, and an established tool before an
  own one.

## Considered Options

* martinfrancois's shared claim workflows, called from three short workflows
* Assignment by hand after a comment, as in the first draft of the publication
* A third-party action for `/take`

## Decision Outcome

Chosen option: "martinfrancois's shared claim workflows, called from three short workflows", because
it is the flow martinfrancois chose for this repository on 2026-12-01 and the one his other public
repositories already run, so a fix there reaches every repository through one Renovate pull
request each.

`.github/workflows/claim-issue.yml`, `claim-reminders.yml` and `pr-claim-check.yml` call the
workflows of the same names at release v1.2.0, pinned by commit, with the inputs martinfrancois's
other repositories use: at most 3 open claims per contributor, a reminder after 14 days and
removal 7 days after it. Only an issue with `help wanted` or `good first issue` can be claimed,
so an issue that still has `needs triage`, is blocked or is taken cannot be
([Issues](../agents/issue-triage.md)). Maintainers have no cap and are never reminded or
unassigned. Renovate updates the pinned commit like any other action.

### Consequences

* Good, because a contributor knows at once whether the issue is theirs.
* Good, because quiet claims return to the pool by themselves.
* Good, because the logic is maintained in one place for all of martinfrancois's public
  repositories.
* Bad, because the flow depends on a repository outside this one. The pin to a commit keeps a
  change there out of this repository until a Renovate pull request for it merges here.
* Bad, because the scheduled workflows run on GitHub's runners every hour and every day, and
  GitHub turns scheduled workflows off after 60 days without activity in the repository. Then
  the reminders and the claim check stop until someone turns them on again in the Actions tab.
* Bad, because the pull request check needs the label `claim conflict` in the repository.

### Confirmation

`CONTRIBUTING.md`, the issue form links, `AGENTS.md` and [Issues](../agents/issue-triage.md)
describe the same flow, and the three callers name this record. A `/take` comment on a test issue
with `help wanted` gets the bot's answer once the repository is public.

## Pros and Cons of the Options

### martinfrancois's shared claim workflows, called from three short workflows

Three workflows in this repository call martinfrancois's reusable workflows for `/take`, the
reminders and the pull request check, pinned to a release commit.

* Good, because it already runs on martinfrancois's other public repositories.
* Good, because the callers hold no logic, only the pin and the inputs.
* Bad, because the repository depends on martinfrancois's `.github` repository for this flow.

### Assignment by hand after a comment, as in the first draft of the publication

A contributor comments that they would like the issue, and the maintainer assigns them when he reads
it.

* Good, because nothing runs.
* Bad, because a claim waits until the maintainer reads it, and two people can ask in the meantime.
* Bad, because quiet claims stay until the maintainer notices them.

### A third-party action for `/take`

An action of another author that assigns the commenter of `/take`.

* Good, because it would need no code of martinfrancois's.
* Bad, because no action found on 2026-12-02 meets the bar of
  [Dependencies](../agents/dependencies.md) for an established tool: the most used,
  `bdougie/take-action`, has 55 stars and no release since 2023, and
  `takanome-dev/assign-issue-action` has 15 stars.
* Bad, because none of them also checks pull requests against claims.

## More Information

The flow, its replies and its inputs are described in the
[README of martinfrancois/.github](https://github.com/martinfrancois/.github#readme). martinfrancois
chose to add it to this repository in the pull request that prepares the publication.
