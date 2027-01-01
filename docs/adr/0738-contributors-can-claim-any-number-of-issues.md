---
status: accepted
date: 2027-01-01
decision-makers: [martinfrancois]
consulted: []
informed: [Maintainers and contributors]
---

# Contributors can claim any number of issues

## Context and Problem Statement

[ADR 0327](0327-contributors-claim-an-issue-with-take-through-the-shared-claim-workflows.md)
introduced a cap of three open issues per contributor, and
[ADR 0400](0400-count-only-issues-without-an-open-pr.md) excluded issues that already had a
matching open pull request from that count. Even with that exclusion, active contributors who
want to pick up more than three ready issues at once are refused by the claim bot, and
enforcing the cap requires open-PR reference scanning, a per-contributor concurrency queue and
hourly refusal follow-up runs.

How many open issues should one contributor be allowed to hold at a time?

## Decision Drivers

* Let willing contributors take as many ready issues as they want without hitting an artificial cap.
* Keep inactive claims from blocking issues indefinitely.
* Keep the shared claim workflows simple and consistent across martinfrancois's public repositories.

## Considered Options

* Remove the per-contributor claim limit
* Keep the three-issue limit excluding issues with open pull requests
* Raise the numeric limit

## Decision Outcome

Chosen option: "Remove the per-contributor claim limit", because martinfrancois decided that
contributors should face no limit on how many open issues they can take, while the existing
inactivity reminders and automatic unassignment (14 days without a pull request or reply, then
unassigned after 7 more days) still release quiet claims back to the pool.

This repository updates its shared claim workflow callers
([claim-issue.yml](../../.github/workflows/claim-issue.yml),
[claim-reminders.yml](../../.github/workflows/claim-reminders.yml) and
[pr-claim-check.yml](../../.github/workflows/pr-claim-check.yml)) to
[martinfrancois/.github v2.0.0](https://github.com/martinfrancois/.github/releases/tag/v2.0.0),
drops `max-open-claims` and `exclude-open-prs`, returns `claim-reminders.yml` to a daily
schedule and supersedes [ADR 0400](0400-count-only-issues-without-an-open-pr.md).

### Consequences

* Good, because contributors can claim any available ready issue without waiting on a slot count.
* Good, because the shared workflows no longer need open-PR slot accounting, a per-contributor
  concurrency queue or hourly refusal follow-up scans.
* Bad, because one contributor can hold many open issues until the inactivity reminder releases
  unused ones or a maintainer unassigns them.

### Confirmation

Check the pinned [shared workflow tests](https://github.com/martinfrancois/.github/blob/v2.0.0/tests/claims.test.mjs):
`/take` and plain-word requests assign or hint without listing held issues per contributor, and
`claim-reminders.yml` runs without claim-limit inputs or refusal scans. Existing checks for
assignees, labels, blockers and competing pull requests still apply.

## Pros and Cons of the Options

### Remove the per-contributor claim limit

The claim bot checks each issue's own availability (open, unassigned, eligible label, unblocked,
no competing open pull request) without counting other issues held by the contributor.

* Good, because contributors are never turned away by a quota when ready issues are open.
* Good, because the claim workflow and reminder workflow stay small and run reminders once a day.
* Bad, because nothing stops one person from claiming many issues at once beyond the inactivity
  unassignment timer and maintainer oversight.

### Keep the three-issue limit excluding issues with open pull requests

Retain `max-open-claims: 3` and `exclude-open-prs: true` from ADR 0400.

* Good, because one contributor cannot reserve more than three issues without opening pull requests.
* Bad, because it blocks active contributors who want to queue more than three tasks at once and
  requires extra API calls and hourly reminder scans.

### Raise the numeric limit

Keep the limit machinery with a larger cap such as five or ten issues.

* Good, because it reduces refusals while keeping an upper bound.
* Bad, because any fixed number stays arbitrary while retaining the full complexity of slot
  accounting and refusal follow-ups.

## More Information

Supersedes [ADR 0400](0400-count-only-issues-without-an-open-pr.md) and narrows
[ADR 0327](0327-contributors-claim-an-issue-with-take-through-the-shared-claim-workflows.md).
[Issue triage](../agents/issue-triage.md) and [CONTRIBUTING.md](../../CONTRIBUTING.md) follow
the same rule.
