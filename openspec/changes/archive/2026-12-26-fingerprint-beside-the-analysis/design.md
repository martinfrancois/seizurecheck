# Design

## Context

Two hashes of the file prove that the verdict belongs to the bytes the report names, because the
analysis reads between them. [ADR
0503](../../../../docs/adr/0503-the-analysis-starts-beside-the-first-fingerprint.md) has the reasons
and the options that lost.

## Goals / Non-Goals

The analysis starts sooner and the proof stays. Another fingerprint and a reader of our own for
FFmpeg are not goals.

## Decisions

- `Input` holds what the file was before the analysis: its fingerprint, or the digests of its
  blocks and the threads that take the fingerprint. The report asks it for the fingerprint and
  waits if need be.
- One thread reads, and the others hash. The blocks go back to the reader, so their number is
  fixed.
- A run that ends early stops them at the next block.

## Risks / Trade-offs

- The file is read once more. That is free only while the system keeps it in memory, so a file
  larger than half of the available memory keeps the order of today.
