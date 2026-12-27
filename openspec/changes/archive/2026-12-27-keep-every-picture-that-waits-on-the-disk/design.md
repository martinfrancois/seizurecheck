# Design

## Context

Pictures go to a temporary file, or stay in memory where no folder takes one or the disk is full. The limit
on them came from the time when all of them were in memory.

## Goals / Non-Goals

No part of a video is decoded twice while the disk has room for its pictures. Changing how much memory is
set aside is not a goal.

## Decisions

The store asks whether the pictures take memory before it drops one. When the disk fills up, it drops the
oldest until the others fit in memory. ADR 0674 has the options that lost and the cases around a full disk.

## Risks / Trade-offs

More pictures wait on the disk, also those that no failure needs in the end.
