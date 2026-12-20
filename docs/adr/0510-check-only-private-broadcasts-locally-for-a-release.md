---
status: accepted
date: 2026-12-23
decision-makers: [martinfrancois]
consulted: []
informed: [maintainers]
---

# Check only private broadcasts locally for a release

## Context and Problem Statement

The release procedure ran the full suite and compared the same public footage on GitHub
and on the maintainer's machine. Only the maintainer has the private recordings. Which
checks need that machine before merging the pull request that release-please prepares?

## Decision Drivers

* A release needs results for Linux, macOS and Windows on the same commit.
* An automatic pull request run omits the public footage.
* The broadcast test can pass when it finds no recordings.

## Considered Options

* Check only private broadcasts locally
* Repeat all checks locally

## Decision Outcome

Chosen option: "Check only private broadcasts locally", because GitHub already runs the
suite and compares the public footage on all three platforms when asked for `footage=all`.
The maintainer runs the broadcast test on the same commit.

That commit is the one whose code is released. For a milestone it is the last commit of the
integration pull request, so both checks run beside its three required ones. The release pull
request runs them only when there was no integration pull request, or code reached `main` after that
commit
([ADR 0471](0471-a-release-that-changes-only-the-version-runs-no-part.md)).
martinfrancois chose this on 2026-12-23. It changes only the checks for a release.

### Consequences

* Good, because the maintainer can check the recordings without waiting for another
  local build and test of the whole workspace.
* Bad, because a green pull request can hide a missing footage run. The maintainer must
  check the manual run and its logs.

### Confirmation

Follow [Cut a release](../releasing.md#cut-a-release). Match the manual CI run and the
local broadcast log to one commit, and check that no code changed after it, apart from
the version. Check the footage results in part 0 on each
platform and look for each held recording's id on a local `checked` line.

## Pros and Cons of the Options

### Check only private broadcasts locally

Run the one test that reads the maintainer's recordings. Use the manual CI run for the
public comparisons.

* Good, because the recordings stay private and the maintainer need not download the
  public footage again.
* Bad, because the maintainer has to match evidence from two places to one commit.

### Repeat all checks locally

Run the full suite and compare all the public footage on the maintainer's machine too.

* Good, because a local failure can help reproduce a problem on a runner.
* Bad, because every release spends time on another full comparison even when all
  three platforms agree.
