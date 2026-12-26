# Design

## Context

The parallel pass starts at twice the second estimate and more. Below that every frame is measured in detail
one after the other.

## Goals / Non-Goals

Ordinary video is checked faster with little more memory, and the results stay the same. The memory from
which the full parallel pass starts is not a goal here.

## Decisions

A second parallel pass takes at most 4 frames together and keeps short queues. It starts at the estimate for
two close frames and 145 bytes per pixel. Where the pictures of several ProRes decoder threads would cost it,
the file decodes on one thread, as it already did for the full pass. ADR 0651 has the options that lost.

## Risks / Trade-offs

Red that flickers over the whole picture takes about twice as long in it.
