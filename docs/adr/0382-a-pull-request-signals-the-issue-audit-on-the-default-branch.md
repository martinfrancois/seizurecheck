---
status: accepted
date: 2026-12-10
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers of the issue workflows]
---

# A pull request signals the issue audit on the default branch

## Context and Problem Statement

Opening and reopening a pull request left its assigned issue In progress even though GitHub
listed the pull request as closing it. Both audit runs stopped before the first job. GitHub
blocked `pull_request_target` under the public repository's default Actions policy.
[The issue records both runs](https://github.com/martinfrancois/seizurecheck/issues/318#issuecomment-7581686764).
How should a pull request start the correction in [ADR 0372](0372-a-workflow-corrects-the-issue-status-where-the-rules-leave-one-choice.md)?

## Decision Drivers

* A closing pull request from a fork needs the same correction as one from this repository.
* Only trusted code on the default branch may use the audit's issue-write permission.
* A change to a pull request's closing reference needs no platform build.

## Considered Options

* Signal the audit with a separate pull request workflow
* Run the audit after the existing CI workflow
* Wait for the scheduled audit

## Decision Outcome

Chosen option: "Signal the audit with a separate pull request workflow", because the four pull
request activities each need one signal and GitHub already starts the audit when a claim
workflow completes.

### Consequences

* Good, because the signal requests no token permissions and its only step runs `true`. The
  audit checks out the default-branch commit for its own event and reads current issue state.
  It consumes no code, artifact, cache or input from the preceding run.
* Good, because a finding or a failed GitHub request fails the audit on the default branch.
  Unrelated issues leave the pull request's checks alone.
* Bad, because a merge conflict prevents a `pull_request` run, and a first-time fork contributor's
  run can await approval. The next issue event, completed signal or claim workflow, daily run
  or manual audit reads the outstanding state.

### Confirmation

Run the xtask test `a_pull_request_signals_the_issue_audit_without_running_its_code_in_the_audit`.
On GitHub, open or reopen a pull request that closes an assigned issue In progress. Check that
the signal completes, the following audit runs on the default branch and its correction changes
the issue to In review. Record the native event and both run links on the
[issue](https://github.com/martinfrancois/seizurecheck/issues/318).

## Pros and Cons of the Options

### Signal the audit with a separate pull request workflow

Listen for opened, edited, reopened and closed pull requests. The signal job touches no repository
files. The audit listens for the workflow's completion, whatever the conclusion. It queries GitHub
for open issues and their closing pull requests.

* Good, because both forks and in-repository branches work under the default Actions policy.
* Bad, because each of the four activities uses a runner to send the signal.

### Run the audit after the existing CI workflow

Listen for completion of CI, which runs the platform checks.

* Bad, because CI skips edits and closures. Adding those activities would run all platform
  checks on edits to descriptions and on closed pull requests.

### Wait for the scheduled audit

Leave the audit to its daily run and the issue and claim events it already handles.

* Bad, because an issue can stay In progress after a contributor has opened a closing pull request.

## More Information

GitHub documents the [public repository policy](https://docs.github.com/en/actions/reference/security/securely-using-pull_request_target#default-policy-for-pull_request_target),
[workflow events and merge conflicts](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#pull_request)
and [approval of contributions from forks](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/approve-runs-from-forks).
