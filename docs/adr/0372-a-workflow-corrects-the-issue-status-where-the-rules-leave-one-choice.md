---
status: accepted
date: 2026-12-09
decision-makers: [martinfrancois, "implementing coding agent, for correcting from the state of every open issue and for the triggers, in the issue martinfrancois opened"]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# A workflow corrects the issue status where the rules leave one choice

Narrowed by [ADR 0382](0382-a-pull-request-signals-the-issue-audit-on-the-default-branch.md), which changes how pull requests start the audit and where its findings appear.

Narrowed by [ADR 0388](0388-todo-and-contributor-eligibility.md), which separates readiness to start from eligibility for outside contributions.

## Context and Problem Statement

[ADR 0301](0301-an-issue-shows-its-state-through-its-status-field.md) keeps an issue's state in
its status field and its labels, and `ci/issue.sh audit` lists every open issue that breaks a
rule of [Issues](../agents/issue-triage.md). Nothing ran the audit unless a person or an agent
remembered to, so an issue opened through a form, assigned in the browser, claimed with `/take`
or closed by hand could drift until the next sweep.
[The issue that asked for a workflow](https://github.com/martinfrancois/seizurecheck/issues/318)
waited for the repository to be public, because hosted runs on the private repository counted
against an allowance that was used up. It asks for three corrections: an issue that gets its first
assignee goes from Backlog or Todo to In progress and loses `help wanted`, an issue whose last
assignee is removed while it is In progress goes back to Todo, and an issue with an open pull
request that closes it goes to In review. Everything else is reported.

Two facts shape the answer:

* GitHub starts no workflow for an `issues` event caused by a workflow's `GITHUB_TOKEN`. The
  claim workflows of
  [ADR 0327](0327-contributors-claim-an-issue-with-take-through-the-shared-claim-workflows.md)
  assign and unassign with that token, so a contributor's claim, which is how a contributor gets
  assigned, and the reminder bot's release start no workflow through their `issues` events.
* A run on 9 December 2026 on a branch of this repository, with only `issues: write`, checked out
  the repository, read `viewerCanSetStatus` as true for `github-actions[bot]`, read the pull
  requests that close an issue, one in another repository included, set an issue's status with
  `setIssueStatus`, and ran `ci/issue.sh audit` to the end.

How does a workflow decide what to correct?

## Decision Drivers

* A correction happens only where the rules leave one choice, and the audit lists the rest.
* A change the workflow misses, such as one made by the claim workflows, is corrected by the next
  run all the same.
* The token may write issues and nothing more, as the issue asks.
* One place holds the rules: `ci/issue.sh`, which people and agents already run.

## Considered Options

* Correct from the state of every open issue, on every run
* Correct from the event that started the run
* A project board with its built-in automations

## Decision Outcome

Chosen option: "Correct from the state of every open issue, on every run", because the claim
workflows' changes start no event-driven run, and a state that a missed event left behind is still
there for the next run to see.

`ci/issue.sh correct` reads every open issue with the query the audit uses and sets the status of
those for which [Issues](../agents/issue-triage.md#what-the-workflow-corrects) leaves one choice.
An issue can start when it is not blocked, no issue that blocks it is open and it does not have
`needs triage`. An assigned issue in Backlog or Todo that can start goes to In progress, an
assigned issue that can start and that an open pull request closes goes to In review, and an issue
In progress with nobody assigned, triaged and without an open pull request that closes it goes to
Todo, or Backlog when it is blocked. The issue asked for the first correction at the moment of the
first assignment; read from the state, it also holds for an issue assigned long ago. It changes the
labels before the status, so that a run that stops between the two leaves an issue the next run
still corrects. On 9 December 2026 no open issue was in any of the three states.

`.github/workflows/issue-audit.yml` runs `correct` and then the audit, with `issues: write` alone,
on the events of issues and pull requests, after each run of the claim workflows, once a day and
by hand. A run for a pull request uses `pull_request_target`, so that a pull request from a fork
gets a token that may write issues; the job checks out the default branch and runs nothing of the
pull request. That run shows on the pull request, so a finding of its audit goes to the summary
and a warning, and the run fails only when a step fails. Every other run fails when the audit
lists an issue. All runs wait in one concurrency group, so two runs never write an issue from two
readings of it; when a run for a pull request replaces a waiting run for an issue, a later run
that is not for a pull request fails on the finding.

### Consequences

* Good, because a claimed or released issue gets its status in the run that follows the claim
  workflow's, without the maintainer.
* Good, because a missed or failed run leaves nothing that the next run does not correct or the
  audit does not list.
* Good, because the rules live in `ci/issue.sh` alone, and the workflow holds only the triggers.
* Bad, because an assigned issue that can start is always In progress. Assigning someone to an
  issue as the next to take it, without starting it, is no longer possible. A step left for the
  maintainer therefore gets `blocked` and `needs human review` besides his assignment, as
  [Issues](../agents/issue-triage.md#creating-an-issue) now says.
* Bad, because every run reads every open issue twice, once for `correct` and once for the audit,
  50 issues per request, also when one issue changed. With the 189 open issues of 9 December 2026
  that is 8 GraphQL requests a run to read them, and each correction makes a few more.
* Bad, because the issue status is in public preview. If GitHub changes the field or its API,
  the workflow fails until `ci/issue.sh` follows.

### Confirmation

`bats ci/tests`, which `ci/check.sh` runs, checks each correction and what stays as it is.
`.github/workflows/issue-audit.yml` names this record. To check it on `main`, take a triaged test
issue in Todo that is not blocked, then assign it, unassign it, assign it again and open a pull
request that closes it, each step after the run of the step before has finished; those runs set
In progress, Todo, In progress and In review.

## Pros and Cons of the Options

### Correct from the state of every open issue, on every run

Each run reads all open issues and corrects every one that is in a state with one allowed
successor, whatever event started the run.

* Good, because it corrects what the claim workflows change, through the run that follows theirs.
* Good, because the daily run repairs whatever a run missed.
* Bad, because it cannot tell "assigned just now" from "assigned long ago", so it cannot leave an
  assigned issue in Todo.

### Correct from the event that started the run

Each run looks at its event: an `assigned` event with one assignee, an `unassigned` event that
leaves none, a pull request that opens with a closing reference.

* Good, because it does exactly what the issue describes, at the moment it happens.
* Bad, because the claim workflows' assignments start no such run, and a contributor gets
  assigned through them.
* Bad, because a run that fails or is skipped leaves the issue wrong until a person notices.

### A project board with its built-in automations

Add every issue to a GitHub project whose automations set a status when an item is added,
closed or merged.

* Good, because GitHub runs it and nothing in this repository needs to.
* Bad, because the board keeps its own status field beside the issue's, which
  [ADR 0301](0301-an-issue-shows-its-state-through-its-status-field.md) rejected, and the labels
  would still drift.

## More Information

The tests run `ci/issue.sh` with [bats-core](https://github.com/bats-core/bats-core) against
`ci/tests/gh`, a stand-in for the GitHub CLI that answers from the issues each test writes and
applies the script's jq programs with [jq](https://github.com/jqlang/jq), where `gh --jq` uses
gojq, the jq implementation built into gh. Both are in `mise.toml`. A Rust test under `xtask` was the other option: `cargo test
--workspace` runs it on macOS and Windows as well, in bash 3.2 and in Git Bash, for a script that
runs on a maintainer's machine and on a Linux runner, and it would still need jq.
