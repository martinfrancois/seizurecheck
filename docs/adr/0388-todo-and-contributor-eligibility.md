---
status: accepted
date: 2026-12-11
decision-makers: [martinfrancois]
consulted: []
informed: [Maintainers and contributors]
---

# Track readiness and contributor eligibility separately

## Context and Problem Statement

[Issue #668](https://github.com/martinfrancois/seizurecheck/issues/668) asks what a
contributor can start. An unassigned issue stayed in Backlog until someone picked it
as next in line. Ready tasks that required private broadcast footage appeared in the
same contributor list as tasks anyone could verify.

## Decision Drivers

* Show work that can start as soon as its last blocker clears.
* Offer contributors work they can finish with the access they have.

## Considered Options

* Derive status from readiness and use an explicit contributor label.
* Offer every ready issue to contributors.

## Decision Outcome

Chosen option: "Derive status from readiness and use an explicit contributor label."
Todo includes ready maintainer work. A triager adds `help wanted` when an outside
contributor can do the work. The claim bot requires that label. An assignment moves
ready work to In progress. The label stays through assignment so that an inactivity
release returns the issue to the same audience.

### Consequences

* Contributors can bookmark the unassigned Todo issues with `help wanted`.
* A triager must check what access implementation and verification require.

GitHub checks the issue state and writes the status in separate API requests. The workflow
reads the state immediately before writing and skips a closed issue. The project accepts
one remaining race to keep status updates automatic. If someone closes an issue between
those requests, assigning an open status reopens it. The issue timeline shows the closure
followed by the automated reopen. Close it again with its original reason and, for a
duplicate, its original issue link. [GitHub issue mutations](https://docs.github.com/en/graphql/reference/issues#setissuestatus)

### Confirmation

Run `bats ci/tests/issue.bats` and follow the link under "Solve an issue" in CONTRIBUTING.md.

## Pros and Cons of the Options

### Derive status from readiness and use an explicit contributor label

Maintainers can see everything ready to start. Contributors can choose issues they can verify.

### Offer every ready issue to contributors

This saves a triage decision but invites claims on issues that require private files or accounts.
