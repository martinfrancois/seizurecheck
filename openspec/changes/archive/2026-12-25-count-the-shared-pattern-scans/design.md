# Design

## Context

The scan runs only for all six rule sets on four threads or more, with memory to spare. The footage
check gives a file of up to 1920x1080 one thread, and the two larger files can't use this scan.

## Goals / Non-Goals

A release check that fails when the scan did not run on real footage. How many frames the scan
served is not a goal, as that depends on timing.

## Decisions

The analysis counts, the command prints the counts on request, and `cargo xtask real-footage
--shared-pattern-scan` demands them. ADR 0497 has the options that lost.

No real clip takes the last two steps of the scan, so a generated clip in the tests of the command
does.

## Risks / Trade-offs

The program starts this scan on the clips only with about 4.5 GB of available memory, so the macOS
runner leaves it out.
