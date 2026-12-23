---
status: accepted
date: 2026-12-10
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# The macOS footage check sets the memory budget for two 4K files

Narrowed by [ADR 0572](0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md),
which raises the budget to 10,000 MB because the estimate rose to 9.6 GB, and by
[ADR 0534](0534-the-estimate-for-flashing-video-has-a-frame-rate-term-of-its-own.md), which raises
it to 11 GB because the estimate rose to 10.4 GB.

## Context and Problem Statement

The macOS ARM64 runner had 6.1 to 6.2 GB available when the 0.1.0 candidate checked the two 4K
files. The program estimated 8.1 GB for the Big Buck Bunny clip and 8.6 GB for Cosmos
Laundromat. It gave no verdict for either. The other 53 results matched.
[The candidate run](https://github.com/martinfrancois/seizurecheck/actions/runs/48330830985)

## Decision Drivers

* The release comparison requires a verdict and matching report digest for both files on macOS.
* The command checks the memory available before analysing a file. A CI setting for these known
  inputs must leave that default in place for users and for the other clips.

## Considered Options

* Set the budget for the two files on the ARM64 runner
* Move the 4K comparison to an Intel runner

## Decision Outcome

Chosen option: "Set the budget for the two files on the ARM64 runner", because that runner
already produced the pinned verdicts and report digests for both at 9000 MB.
[The native 4K comparison](https://github.com/martinfrancois/seizurecheck/actions/runs/48353993795)

### Consequences

* Good, because the same ARM64 job checks the whole set with the same build.
* Bad, because the runner may page during these two analyses.

### Confirmation

Run `gh workflow run ci.yml --ref main -f footage=all`. The macOS part 0 log must show both
named clips matching and the complete result count with no skips or errors.
[Issue 636](https://github.com/martinfrancois/seizurecheck/issues/636)

## Pros and Cons of the Options

### Set the budget for the two files on the ARM64 runner

`ci/macos-footage.sh` runs the release executable with the arguments from `xtask real-footage`.
For the two measured filenames it adds `--memory-mb 9000`. The task verifies the files' digests
before it starts their analyses and already schedules each of them alone.

* Good, because the wrapper changes only the memory budget. The pins and the comparison stay
  in the existing task.
* Bad, because a future file with the same problem needs its own measurement.

### Move the 4K comparison to an Intel runner

The Intel Mac in the first comparison had enough memory to run both files with the default
budget.

* Good, because it checked both faster than the smaller ARM64 runner.
* Bad, because splitting the clips between architectures would leave the 4K results unverified
  on the ARM64 build in the ordinary run.
