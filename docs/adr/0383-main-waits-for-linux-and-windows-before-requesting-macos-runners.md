---
status: accepted
date: 2026-12-10
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Main waits for Linux and Windows before requesting macOS runners

Narrowed by
[ADR 0410](0410-a-push-to-main-reuses-the-run-that-passed-on-the-same-tree.md), under which a push
to main runs its parts, and requests macOS runners, only when no earlier run passed its tree.

## Context and Problem Statement

A pull request and the push that follows a merge each request four macOS jobs. The account
has five runners. On the installer pull request the last macOS job waited over nineteen
minutes before it began. Which event should get the next available runners?
[Queue measurements](https://github.com/martinfrancois/seizurecheck/issues/648)

## Decision Drivers

* Each revision must pass the complete Linux, Windows and macOS checks.
* The pull request's checks determine when a change can merge.
* A complete footage comparison can occupy a macOS runner for hours.

## Considered Options

* Wait for the other platforms on a push to main
* Request every runner as soon as a workflow starts

## Decision Outcome

Chosen option: "Wait for the other platforms on a push to main". The macOS jobs use the
same test groups and steps as a pull request. They still run if a Linux or Windows part fails.
The required checks wait for both matrices and check the conclusion of each named part.

### Consequences

* A new pull request can use the macOS runners while main runs its other checks.
* Main takes longer. Concurrent pull requests and manual runs still compete for the same slots.
* Linux and Windows run the remaining core tests in a separate job. The native jobs allocate
  900 MB per processor for concurrent broadcast tests on these dedicated runners, 2,700 MB on
  macOS and 3,600 MB on Windows. Linux reads the machine and control-group limits.

### Confirmation

Compare the queue delay, longest executing shard and creation-to-completion time on consecutive
merge and pull request runs. The xtask workflow tests check the part list and that main and
pull requests execute the same macOS steps. A release candidate still runs every whole-file
comparison on the three platforms.

## Pros and Cons of the Options

### Wait for the other platforms on a push to main

The push starts its macOS parts after the other native checks finish.

* Good, because the main run executes useful work while a pull request can start on macOS.
* Bad, because macOS starts later even when every runner is idle.

### Request every runner as soon as a workflow starts

A single matrix requests macOS, Linux and Windows runners together on every event.

* Good, because an isolated main run finishes sooner.
* Bad, because a main run can occupy four of the five runners just as a new pull request opens.
