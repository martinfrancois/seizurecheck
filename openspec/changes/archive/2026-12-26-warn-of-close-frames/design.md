# Design

## Context

ISO 9241-391 merges flashes that are 1/65 s apart or closer, and the Trace proposal those within 15 ms.
Until two frames are that close, both rule sets read the count of another rule set. From then on each
keeps its own to the end of the file.

## Goals / Non-Goals

A user is told before the memory runs short. A video with even frame times gets no new warning, and the
faster parallel pass starts at the same memory as before. Giving the memory back once such a pair is a
second old is not a goal, that is work on the analysis.

## Decisions

The command compares the times of each frame and the next one while it hands them to the analysis. It
warns once, only when it gave no warning at the start. ADR 0652 has the options that lost.

## Risks / Trade-offs

The warning comes while the analysis runs, so a user who stops it has lost that time.
