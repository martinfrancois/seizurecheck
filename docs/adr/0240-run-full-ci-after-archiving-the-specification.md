---
status: accepted
date: 2026-11-18
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers]
---

# Run full CI after archiving the specification

Narrowed by
[ADR 0303](0303-one-complete-check-may-cover-several-pull-requests-while-the-repository-is-private.md)
while the repository was private: the complete `ci/run` could pass on a combined branch of several
approved pull requests, not on the final commit of each. That ended when the repository became
public.

Narrowed by [ADR 0438](0438-the-hosted-checks-are-the-merge-gate-and-checks-run-locally-before-a-push.md): each
pull request needs focused local tests. A pull request of a milestone needs the Linux check, and the
milestone's integration needs all three and one complete local `ci/run`.

Narrowed by [ADR 0510](0510-check-only-private-broadcasts-locally-for-a-release.md)
on release pull requests: no complete local `ci/run` is needed, and
[Cut a release](../releasing.md#cut-a-release) names the checks.

## Context and Problem Statement

The workflow ran full CI, archived the OpenSpec change, and ran full CI again. Archiving merges
the specification delta and moves the change documents; it does not change the implementation.
The two runs repeat the flash, pattern, decoder and command suites. How can both forms of the
specification be checked without repeating every implementation test for that document move?

## Decision Drivers

* Active specification deltas and archived specifications must both be validated.
* The final commit must pass every required CI check before merge.
* Unchanged implementation tests need not run twice solely because documents moved.
* Review rounds, findings and merge conditions remain mandatory.

## Considered Options

* Validate the active change, archive, then run full CI
* Run full CI both before and after archiving

## Decision Outcome

Chosen option: "Validate the active change, archive, then run full CI", because strict validation
checks the active delta and the final full run checks the merged specification alongside the
implementation. The affected tests still run during development before review.

The final commit must pass `ci/run`. Behavior changes after a review or a rebase onto a changed
base still require validation of the resulting final commit. This decision changes only the
placement of archiving; it does not remove a CI check or reduce the review-round budget.

### Consequences

* Good, because moving specification documents does not duplicate the full test suite.
* Good, because full CI tests the same archived tree that will be committed and merged.
* Bad, because a failure discovered by full CI can require editing an already archived change.

### Confirmation

Follow `docs/agents/default-workflow.md`: retain the active change's strict-validation result,
archive it, and retain a successful `ci/run` for the final commit. Check that review fixes and
rebases are covered by that final run.

## Pros and Cons of the Options

### Validate the active change, archive, then run full CI

Run focused development checks and strict delta validation before archiving. Run every CI check
after archiving.

* Good, because both specification states are checked and the implementation has one final gate.
* Bad, because final failures require updates to the archived artifacts when they affect the spec.

### Run full CI both before and after archiving

Run every check on the active change, then repeat every check after moving its documents.

* Good, because this keeps the previous sequence.
* Bad, because the second implementation test run repeats work when only specifications moved.
