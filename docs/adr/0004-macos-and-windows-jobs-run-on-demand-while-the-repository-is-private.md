---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# macOS and Windows jobs run on demand while the repository is private

Narrowed by [ADR 0295](0295-the-public-repository-requires-the-three-platform-jobs-before-a-merge.md):
on the public repository a ruleset requires the three jobs before a merge.

## Context and Problem Statement

seizurecheck must give identical verdicts on Linux, macOS and Windows, and one condition for
publishing it is that all three are green on the whole reference set. GitHub gives an account a
monthly allowance of hosted minutes for its private repositories and counts macOS and Windows
minutes at a higher rate than Linux ones. martinfrancois's account regularly uses that allowance up,
and a job then fails without running a step. The development machine runs Linux. Which jobs
should the workflow have, and when should each run, so that the platform evidence exists when it
can be paid for and becomes mandatory when it is free?

## Decision Drivers

* The three-platform jobs must exist and be kept working from the first day, so that publication
  is not the first time anyone tries them.
* A private repository must not spend minutes it does not have.
* Publication must not depend on someone remembering to edit the workflow.
* A maintainer must be able to ask for the full matrix on one branch.

## Considered Options

* One matrix whose macOS and Windows entries depend on the repository's visibility
* Linux only until publication
* All three platforms on every pull request from the start
* A separate workflow file for macOS and Windows

## Decision Outcome

Chosen option: "One matrix whose macOS and Windows entries depend on the repository's visibility",
because it keeps the two expensive jobs defined and runnable now, costs nothing until someone
starts them, and turns into the full matrix at publication without an edit.

### Consequences

* Good, because `gh workflow run ci.yml --ref <branch>` gives a branch its three-platform run
  whenever minutes are available.
* Good, because once the repository is public every pull request and every push to `main` runs
  all three platforms.
* Good, because `macos-15` is an ARM64 machine, so the same job also shows the ARM64 result.
* Bad, because while the repository is private a change that breaks only macOS or Windows is
  found late: at the next manual run, or at publication. Pull requests say that the two jobs were
  not run.
* Bad, because the workflow only makes the jobs run. Making them mandatory needs a ruleset for
  `main` that requires the three jobs, set in the repository settings when it becomes public.
* Bad, because the macOS and Windows entries had never run when this record was written. The
  Linux entry ran and passed on the pull request that added the workflow. `actionlint` checks the
  syntax in `ci/check.sh`, and the first macOS and Windows run may still find mistakes only a
  runner shows.

### Confirmation

`.github/workflows/ci.yml` has one job with a three-entry matrix and an `exclude` expression that
reads `github.event.repository.visibility` and `github.event_name`. On a private repository a
pull request or a push to `main` starts one job, `Check on ubuntu-24.04`, and a manual run starts
three. `docs/agents/local-ci.md` describes the same behaviour.

## Pros and Cons of the Options

### One matrix whose macOS and Windows entries depend on the repository's visibility

A single job with the matrix `ubuntu-24.04`, `macos-15`, `windows-2025`, where an `exclude`
expression removes the last two unless the run was started by hand or the repository is public.
The Linux entry calls `ci/run`, and the other two install Rust with the runner's rustup and call
`ci/check.sh platform`.

* Good, because one file describes all three platforms and stays in review with every change.
* Good, because the same pattern is in use in another of martinfrancois's repositories.
* Bad, because the `exclude` expression is harder to read than a plain list.

### Linux only until publication

The workflow has a Linux job. macOS and Windows jobs are written when the repository goes public.

* Good, because the workflow is as simple as it can be.
* Bad, because the first macOS or Windows run would happen at publication, with months of code
  that never met those platforms.

### All three platforms on every pull request from the start

The plain matrix, with no condition.

* Good, because every change gets full evidence.
* Bad, because macOS and Windows minutes count several times over against an allowance that is
  already too small. Once it is used up, every job fails without running, the Linux one
  included.

### A separate workflow file for macOS and Windows

`ci.yml` runs Linux. A second file with only a manual trigger runs the other two.

* Good, because each file is simple.
* Bad, because publication would need an edit to give the second file pull request triggers, and
  the two files would repeat their steps.

## More Information

The interview assumed that martinfrancois's private repositories have no hosted minutes at all. On
2026-11-13 the Linux job of the pull request that added the workflow ran and passed, so the
allowance was not used up that day. The decision holds in both cases.

Where the decision comes from: the planning interview of 2026-11-13. Of three options put to
martinfrancois (Linux locally with manual macOS and Windows runs, Linux only until publication, and
a public repository from the start) he picked the first at 19:00 UTC. A public repository from the
start was rejected because an unfinished tool that gives verdicts about seizure risk should not
be public early. How the workflow expresses the choice, one matrix with an `exclude` expression,
is the implementing coding agent's.

martinfrancois's decision says that the main repository is verified on Linux locally with every
change, that its macOS and Windows jobs exist from the first day and run by manual dispatch when
minutes are available, and that they become mandatory on every pull request when the repository
goes public.

Unlike the Linux job, the macOS and Windows jobs do not use the container image, which is a Linux
image. They run only the checks that compile and run code. Formatting, decision records, specs,
dependency rules and workflow lint read text that is the same on every platform and run once, in
the Linux job.
