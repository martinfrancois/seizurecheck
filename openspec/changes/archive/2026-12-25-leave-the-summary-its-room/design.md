# Design

## Context

The HTML report nobody asked for is in place when the summary is written, because the summary names its
path. Both can go to the same disk.

## Goals / Non-Goals

The verdict and one complete summary. Keeping that report is not a goal.

## Decisions

When the summary finds no room, the report is removed and the rest of the summary is written after what
is already in the file. ADR 0606 has the options that lost.

## Risks / Trade-offs

What is already written can name the report. A line after the summary then says that it was removed.
