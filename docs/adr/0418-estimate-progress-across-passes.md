---
status: accepted
date: 2026-12-19
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers]
---

# Estimate progress across passes

Narrowed by [ADR 0520](0520-a-reader-that-stops-early-changes-nothing-about-the-run.md): 100% also
shows when the reader of standard output stops early.

## Context and Problem Statement

[Issue 704](https://github.com/martinfrancois/seizurecheck/issues/704) recorded over seven
minutes at 99% on a film. The command had almost finished reading frames once. It still
had to replay some of them and write the reports. How should the terminal show work that
the command discovers during analysis?

## Decision Drivers

* A person waiting for a report needs to know whether the command is still working.
* Workers read stretches out of order. A later attempt can read earlier frames again.
* The last write can fail even after the command has placed all the reports.

## Considered Options

* Reserve part of the estimate for later passes
* Divide the frame position by the file's frame count

## Decision Outcome

Chosen option: "Reserve part of the estimate for later passes", because the last frame
of the first pass leaves an unknown amount of replay and output work.

The first pass takes roughly two thirds of the estimate. Replay, fields and still frames
share most of the rest. A retry that starts at or above its planned end takes half of the
space left before final output. These weights estimate work. They do not predict time.

When workers choose stretches and retries as they go, show their combined count and elapsed
time. Resume the percentage once the command knows what remains. Only a successful flush
after all requested writes earns 100%.

### Consequences

* Good, because a retry starts a fresh count without sending the estimate backwards.
* Bad, because a check that skips replay or fields jumps ahead at the next stage.

### Confirmation

Run `ci/run cargo test -p seizurecheck-cli --bin seizurecheck progress`. Check a film in
a terminal with JSON and HTML output. Redirect standard output to a failing writer and
verify that the line clears without showing completion.

## Pros and Cons of the Options

### Reserve part of the estimate for later passes

Count the frames within each pass and advance through its share of the estimate.

* Good, because skipped stages need no prediction of their cost.
* Bad, because a large HTML report can take longer than its share suggests.

### Divide the frame position by the file's frame count

Use the latest frame number for every pass.

* Good, because a single pass needs only the frame count.
* Bad, because replay visits frames out of order and writing reports visits none.
