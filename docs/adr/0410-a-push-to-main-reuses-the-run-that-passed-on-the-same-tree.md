---
status: accepted
date: 2026-12-18
decision-makers: [implementing coding agent, on martinfrancois's request of 2026-12-18 for the shortest hosted CI time that costs nothing and keeps every check]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A push to main reuses the run that passed on the same tree

Narrowed by [ADR 0471](0471-a-release-that-changes-only-the-version-runs-no-part.md): the push of a
release that changes only the version and the changelog runs no part, though `Cargo.lock` changes.

## Context and Problem Statement

The ruleset on `main` merges a pull request only once `Check on ubuntu-24.04`, `Check on macos-15`
and `Check on windows-2025` passed on a branch that is up to date with `main`
([ADR 0295](0295-the-public-repository-requires-the-three-platform-jobs-before-a-merge.md)). The
push of the merge then ran every part again. On 17 and 18 December 2026 seven pushes to `main`
took 33 to 46 minutes, a median of 38, and each held four of the account's five macOS runners for
about 17 to 22 minutes, while the next pull requests waited for those runners: the queue before a
macOS part of a pull request reached 14 minutes. Squash and rebase merges of a branch that is up
to date give the commit on `main` the tree the pull request's run checked. Can the push take the
result of that run without weakening what every revision on `main` has passed?

## Decision Drivers

* Every revision that reaches `main` has passed the complete Linux, macOS and Windows checks.
* A run counts only for the tree it checked. A pull request run checks the merge of its head into
  the base branch, not its head, and a run from a fork runs the fork's workflow.
* A fault in the lookup must fall back to running every part, never to a pass.
* The pull requests restore the dependency caches that `main` saves
  ([ADR 0374](0374-the-macos-and-windows-jobs-restore-the-compiled-dependencies-from-a-cache.md)).
* An established action comes before a script of our own
  ([Dependencies](../agents/dependencies.md#established-solutions-before-own-ones)).

## Considered Options

* A recorded tree for each platform, checked by a script of ours
* fkirc/skip-duplicate-actions
* Run every part on every push, as before

## Decision Outcome

Chosen option: "A recorded tree for each platform, checked by a script of ours", because it
accepts a run only for the tree that run checked, and skip-duplicate-actions compares the tree of
the head commit, which a pull request run does not check.

Each `Check on <os>` job that verified its own parts saves an artifact named
`passed-<os>-<tree>`, where `<tree>` is the tree of the commit its run checked out. On a push to
`main`, the job `Find a run that passed this tree` runs `ci/passed-run.sh`. It takes a run when:

* the run holds the artifact for all three platforms under the tree of the pushed commit,
* the run is of `.github/workflows/ci.yml` and its head commit has that tree too, so that a run of
  another tree, from a fork for instance, cannot name this one,
* the latest attempt of each of its three `Check on <os>` jobs passed.

The push then runs no part, and its three `Check on <os>` jobs check that every part of that run
passed, with the same list `ci/check.sh parts` prints. When the script finds no such run, or a
call to GitHub fails, every part runs as before, with macOS after Linux and Windows as
[ADR 0383](0383-main-waits-for-linux-and-windows-before-requesting-macos-runners.md) decided.

A push runs every part when it changes a file that goes into the key of the dependency cache:
`Cargo.lock`, a `Cargo.toml`, `rust-toolchain.toml`, `.cargo/config.toml`, the FFmpeg pin,
`xtask/src/ffmpeg.rs`, `xtask/src/main.rs`, or `ci.yml`, which sets the cache step. Its part 0 on
macOS and Windows then saves the cache that later pull requests restore.

### Consequences

* Good, because a push that follows a merge ends in about a minute and needs no macOS runner, so
  the five macOS runners serve the pull requests.
* Good, because a push of a tree no run passed, such as a merge by the admin bypass, still runs
  every part.
* Bad, because a tree is checked once, not twice. A test that fails now and then shows up in the
  pull request run only. A change of the hosted images, or a new advisory that `cargo deny`
  reads, between the pull request run and the push shows up in the next run instead.
* Bad, because `ci/passed-run.sh` and its tests are ours to keep.
* Neutral, because the artifacts are a few bytes each and expire with the repository's artifact
  retention; a tree whose artifacts expired runs every part.

### Confirmation

`ci/tests/passed-run.bats` runs `ci/passed-run.sh` against recorded API answers: a run that passed
every platform on the tree is taken; a changed `Cargo.lock` or `ci.yml`, a head commit of another
tree, a failed latest check, a platform without the artifact, a run of another workflow and a
failing call to GitHub each give a full run. The xtask test
`a_push_to_main_runs_no_part_when_it_reuses_a_run_of_its_tree` checks that the part jobs are skipped
only when the script found a run, that the checks then read that run, and that the artifact name
is the one the script looks for. On a reused push, the log of `Find a run that passed this tree`
names the run, and each `Check on <os>` lists that run's parts.

## Pros and Cons of the Options

### A recorded tree for each platform, checked by a script of ours

The job `Check on <os>` saves `passed-<os>-<tree>` after it verified its parts, and
`ci/passed-run.sh` looks the artifacts up through the GitHub API on a push to `main`.

* Good, because the artifact names the tree the run actually checked, also for a pull request
  run, which checks a merge commit.
* Good, because the artifact exists before the required check reports, so a merge never outruns
  it.
* Bad, because it is about 100 lines of shell and bats of our own.

### fkirc/skip-duplicate-actions

[fkirc/skip-duplicate-actions](https://github.com/fkirc/skip-duplicate-actions) (546 stars,
release 5.3.3 on 6 December 2026) skips a run when an earlier successful run of the same workflow
had the same tree, with `skip_after_successful_duplicate`.

* Good, because it is an established action.
* Bad, because it reads the tree of a run's head commit. A pull request run checks the merge of
  that head into the base branch as it was when the run started, so a run of a branch that was
  behind `main` would count for a tree it never checked.
* Bad, because it takes the conclusion of the whole run, not of the three required checks.

### Run every part on every push, as before

Every push to `main` runs all parts, macOS after Linux and Windows.

* Good, because each tree is checked twice, on two sets of runners.
* Bad, because each merge holds four macOS runners for 17 to 22 minutes and the push takes 33 to
  46 minutes to report.

## More Information

The pushes to `main` before this change, all with every part on all three platforms:
[50041546518](https://github.com/martinfrancois/seizurecheck/actions/runs/50041546518) 40.1
minutes, [50177996720](https://github.com/martinfrancois/seizurecheck/actions/runs/50177996720)
33.2, [50181554343](https://github.com/martinfrancois/seizurecheck/actions/runs/50181554343)
46.4, [50186559808](https://github.com/martinfrancois/seizurecheck/actions/runs/50186559808) 45.4,
[50191657776](https://github.com/martinfrancois/seizurecheck/actions/runs/50191657776) 35.2 and
[50195207673](https://github.com/martinfrancois/seizurecheck/actions/runs/50195207673) 37.9, from
the creation of the first job to the end of the last.
