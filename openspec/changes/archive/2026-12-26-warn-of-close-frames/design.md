# Design

## Context

ISO 9241-391 merges flashes that are 1/65 s apart or closer. Until two frames are that close, it reads the
count of another rule set that counts alike. From then on it keeps its own to the end of the file.

## Goals / Non-Goals

A user is told before the memory runs short. Under all six rule sets and the default viewing condition a
video without such a pair gets no new warning, and the faster parallel pass starts at the same memory as
before. The second estimate rises only for the four rule sets whose peaks came to 95% of it or more.
Giving the memory back once such a pair is a second old is not a goal, that is work on the analysis.

## Decisions

The command asks the analysis how close two frames have to be, and compares the times of each frame and
the next one while it hands them over. It warns once, only when it gave no warning at the start. A run
that starts again warns again only for pictures of another size. ADR 0652 has the options that lost.

## Risks / Trade-offs

The warning comes while the analysis runs, so a user who stops it has lost that time.
