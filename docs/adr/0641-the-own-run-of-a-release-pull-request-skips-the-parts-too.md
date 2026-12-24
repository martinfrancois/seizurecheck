---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The own run of a release pull request skips the parts too

## Context and Problem Statement

release-please opens the release pull request with the token of a workflow. GitHub creates the CI run
of such a pull request and holds it until a maintainer approves it. [ADR
0471](0471-a-release-that-changes-only-the-version-runs-no-part.md) lets only a run by hand and the
push to `main` skip the parts.

The release pull request of 0.5.0 showed on 2026-12-24 that this doesn't save the wait:

* A run by hand passed the three required checks on its commit in about a minute. GitHub still showed
  the pull request as blocked and without checks, because its own run was held. After the approval,
  that run checked every part.
* Then `main` moved. A maintainer rebased the pull request, so its new run started without an
  approval. It checked every part again, and GitHub merged the pull request once it had passed.

Which run does a release rest on?

## Decision Drivers

* A release that changes only the version waits for no part, as ADR 0471 wants.
* No release is merged past the ruleset, which an administrator can bypass.
* A change of anything else runs every part.

## Considered Options

* The pull request's own run compares the changed lines too
* Approve the held run and let it check every part
* Merge as an administrator after the run by hand

## Decision Outcome

Chosen option: "The pull request's own run compares the changed lines too", because GitHub counts
that run, and `ci/version-only.sh` proves the same for it as for a run by hand.

The job `Find out whether only the version changed` also runs for a pull request onto `main` whose
branch starts with `release-please--` and lies in this repository. The name of the branch only starts
the comparison. The script decides. A pull request onto another branch runs every part: the script
reads the merge with that branch, and the checks would stay when the pull request is pointed at `main`
later.

### Consequences

* Good, because one approval and about a minute take the place of a run by hand and a complete run.
* Good, because a pull request from a fork never skips a part this way, whatever its branch is called.
* Bad, because someone still has to approve the held run for each release.
* Bad, because every part still runs when the commit of `main` below changed only Markdown,
  unless someone ran CI by hand on it. No other run checks such a commit on every platform.
* Neutral, because a run by hand still skips the parts, and is still the way to ask for footage.

### Confirmation

The test `a_release_that_changes_only_the_version_runs_no_part` in `xtask/src/main.rs` reads the
condition in `ci.yml`. The release pull request of 0.6.0 is the first one that runs it.

## Pros and Cons of the Options

### The pull request's own run compares the changed lines too

One more event starts the job that ADR 0471 added.

* Good, because the script and its tests stay as they are.
* Bad, because the condition of the job gets longer.

### Approve the held run and let it check every part

Nothing in the workflow changes.

* Good, because it needs no code.
* Bad, because the release waits about 20 minutes for checks of code that has passed them.

### Merge as an administrator after the run by hand

The administrator's right to pass over the ruleset replaces the check that GitHub does not count.

* Good, because it is the fastest.
* Bad, because the same step would also merge a release whose checks failed.
