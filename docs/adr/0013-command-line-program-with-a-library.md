---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# A command-line program with a reusable library inside

Narrowed by [ADR 0679](0679-seizurecheck-is-a-command-line-tool-and-no-rust-library.md): the library inside is an
internal part of the command. A program of its own, such as a desktop front end, starts the command.

## Context and Problem Statement

The Trace Center names creators, social platforms and streaming services as the users of an open
analysis tool. Two of those three run large numbers of files without a person watching. Existing
tools come as a desktop application (Harding FPA, PEAT), a library with a small command-line demo
(IRIS) or an online service (Luma). What form does version 1 take for the person running it?

## Decision Drivers

* Batch runs and CI gates need a program that runs without a window.
* The verdict must be the same on every platform ([ADR 0007](0007-definite-verdict-per-standard-and-version.md)).
* A later desktop or browser front end should reuse the analysis without changing it.

## Considered Options

* Command-line program with a reusable library inside
* Desktop application with a window
* Web page that analyses in the browser

## Decision Outcome

Chosen option: "Command-line program with a reusable library inside", because it serves the batch
users and a front end can be added later on top of the same library. The user passes a video file
and gets a JSON result and a self-contained HTML report with a timeline and marked frames.

Origin: interview decision by martinfrancois, Q4, 2026-11-13. His answer was the end of a message
that also sent a link
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 18:10:00 UTC):

> Q4 1

This was the agent's recommendation.

### Consequences

* Good, because seizurecheck can run in scripts, batch jobs and CI, and its exit code can gate a build
  ([ADR 0027](0027-command-defaults-exit-codes-and-report.md)).
* Good, because the analysis lives in a library with no user interface, which a desktop or web front
  end can call later.
* Bad, because people who never use a terminal need a front end that does not exist yet; graphical
  front ends are "not yet" ([ADR 0026](0026-version-1-scope-files-in-verdicts-out.md)).

### Confirmation

The workspace has a library crate for the analysis and a crate that builds the `seizurecheck` binary
([ADR 0006](0006-start-the-workspace-with-a-core-library-and-a-command-line-crate.md)). The
command's behaviour is specified in `openspec/specs/` and covered by its tests.

## Pros and Cons of the Options

### Command-line program with a reusable library inside

A `seizurecheck` command that takes a file and writes a JSON result and an HTML report, built on a
library that holds all the analysis.

* Good, because it fits unattended runs and gives the same verdict on every platform.
* Bad, because it is the least approachable form for non-technical users.

### Desktop application with a window

Open a file, watch the analysis, click through the failures.

* Good, because it is approachable for an editor or producer.
* Bad, because it does not fit batch runs, and a user interface on three platforms is a large
  project of its own.

### Web page that analyses in the browser

Nothing to install, and the video never leaves the computer.

* Good, because it needs no installation.
* Bad, because it is slower and limited in file size and formats.

## More Information

How the crates are laid out is the implementing agent's choice, recorded in [ADR
0006](0006-start-the-workspace-with-a-core-library-and-a-command-line-crate.md). Interview trace:
[design interview](../design-interview-2026-11-13.md), Q4.
