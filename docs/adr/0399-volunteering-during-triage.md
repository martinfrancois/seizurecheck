---
status: accepted
date: 2026-12-13
decision-makers: [martinfrancois]
consulted: []
informed: [Maintainers and contributors]
---

# Let people volunteer before triage and wait for assignment

## Context and Problem Statement

A bug reporter may want to fix the bug. The claim bot waits for a ready issue with
`help wanted`, as [ADR 0388](0388-todo-and-contributor-eligibility.md) describes.
A feature starts in Ideas, and the maintainer opens the issue. How can either
contributor volunteer without starting work the project has yet to accept?

## Decision Drivers

* Let contributors express interest where they describe the problem.
* Check for existing work and blockers before anyone starts.

## Considered Options

* Assign volunteers during triage.
* Assign reporters as soon as they tick the box.
* Require everyone to return and comment `/take`.

## Decision Outcome

Chosen option: "Assign volunteers during triage." The bug form records an offer.
For an approved feature, the maintainer checks the linked Ideas discussion for
volunteers. A clear offer in a comment counts too. The maintainer checks eligibility
and confirms the assignment before work starts. The shared claim workflow still
handles `/take` on available issues.

### Consequences

* Contributors who already volunteered can get an assignment without asking twice.
* The maintainer has to check for offers, including on the linked discussion.

### Confirmation

Check the optional Implementation field in the [bug form](../../.github/ISSUE_TEMPLATE/bug_report.yml)
and the [triage steps](../agents/issue-triage.md#new-issues-from-the-issue-forms).
The [feature form](../../.github/ISSUE_TEMPLATE/feature_request.yml) still asks
the maintainer for the approved discussion.

## Pros and Cons of the Options

### Assign volunteers during triage.

The maintainer checks the offer when deciding whether the work is ready.

* Good, because someone who already volunteered gets a direct answer.
* Bad, because assignment waits for a maintainer.

### Assign reporters as soon as they tick the box.

A workflow would assign the reporter when the issue opens.

* Good, because the reporter sees an immediate result.
* Bad, because a duplicate or blocked report would look ready to start.

### Require everyone to return and comment `/take`.

The bot would handle every claim after the issue becomes available.

* Good, because the bot checks the claim rules.
* Bad, because someone who already volunteered must watch for the label and ask again.
