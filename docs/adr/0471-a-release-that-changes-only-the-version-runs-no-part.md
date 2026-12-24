---
status: accepted
date: 2026-12-23
decision-makers: [martinfrancois, "implementing coding agent, for what the script proves and where it runs"]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# A release that changes only the version runs no part

Narrowed by [ADR 0641](0641-the-own-run-of-a-release-pull-request-skips-the-parts-too.md): the job that
finds this out also runs for the release pull request's own run, not only by hand and on the push.

## Context and Problem Statement

release-please opens a pull request that raises the version of seizurecheck's own packages and writes
`CHANGELOG.md`. The ruleset asks for the three platform checks on it
([ADR 0295](0295-the-public-repository-requires-the-three-platform-jobs-before-a-merge.md)), and its
merge changes `Cargo.lock`, so the push to `main` runs every part once more
([ADR 0410](0410-a-push-to-main-reuses-the-run-that-passed-on-the-same-tree.md)). Both check code
that a run just passed. On 2026-12-23 martinfrancois asked to skip them when the version is all that
changes. How does the workflow know that nothing else changed?

## Decision Drivers

* A release does not wait for checks of code that passed them already.
* A change of anything else must run every part. So must a fault in finding out.
* The ruleset keeps its three required checks, and every merge meets them.

## Considered Options

* A script compares every changed line, and the parts are skipped
* Merge the release pull request without its checks
* Trust the name of the release branch
* Run every part, as before

## Decision Outcome

Chosen option: "A script compares every changed line, and the parts are skipped", because it proves
the claim for each release instead of assuming it, and the required checks still report.

`ci/version-only.sh` compares the release with the commit of `main` below it. It succeeds when:

* only `CHANGELOG.md`, `.release-please-manifest.json`, `Cargo.toml` and `Cargo.lock` files changed,
  and none is new, gone or has another mode;
* each changed line of a `Cargo.toml` ends in release-please's marker and differs in the version
  alone, and each one of a lockfile is the version of a package without a `source`,
  and every such version is the new one, so none stayed behind;
* a run passed the tree of that commit of `main` on every platform, as `ci/passed-run.sh` finds it.

The job `Find out whether only the version changed` runs it on a push to `main`, and on a run started
by hand on the release branch. No part runs then, and the three `Check on <os>` jobs pass and say
why. A run started with `footage` set to `harmless` or `all` runs everything. The run records no
tree, so it never stands for a run that checked something.

The release workflow still builds each archive on its own platform and runs the smoke test on it
before it publishes anything.

### Consequences

* Good, because a release waits about a minute instead of 20 minutes or more, twice.
* Good, because an edit pushed onto the release branch gets every check, and so does a release that
  left one of the versions behind.
* Bad, because a fault that only a new version number brings out, such as a pinned report that holds
  the number, shows in the smoke test of the release build or in the next pull request.
* Bad, because no check reads the wording of the new changelog section. A commit subject with a word
  that `check-wording` refuses fails the next pull request.
* Bad, because the caches of the macOS and Windows jobs are not saved again under the lockfile of the
  release. The next change of a dependency does that.

### Confirmation

`ci/tests/version-only.bats` tests which changes count. The test
`a_release_that_changes_only_the_version_runs_no_part` in `xtask/src/main.rs` reads the conditions in
`ci.yml`. On 2026-12-23 the script accepted the release pull request of 0.5.0 as release-please had
opened it.

## Pros and Cons of the Options

### A script compares every changed line, and the parts are skipped

A job of a few seconds decides, and the matrix of parts does not start.

* Good, because the names of the required checks stay and always report.
* Bad, because a new kind of file that release-please changes has to be added to the script. Until
  then every part runs.

### Merge the release pull request without its checks

The ruleset makes an exception for the release pull request.

* Good, because it needs no code.
* Bad, because nothing checks that only the version changed.
* Bad, because the push to `main` still runs every part.

### Trust the name of the release branch

The parts are skipped for a branch whose name starts with `release-please--`.

* Good, because the condition is one line.
* Bad, because anyone who can push could put code on that branch and have it pass.

### Run every part, as before

Fifteen parts run on the release pull request and fifteen on the push that merges it.

* Good, because the released commit has a complete run of its own.
* Bad, because they check the same code as the run before, only under another version number.
