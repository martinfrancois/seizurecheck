# Design

## Context

A quick scan of the rows decides which of them the exact check of flat stripes reads. It works on
exact levels on one thread and on quantized levels when 8-bit SDR video is analysed in batches. The
scan on quantized levels had a fixed limit of 11 transitions from a time when two pairs were not yet
enough.

## Goals / Non-Goals

Give the same interpretations on any number of threads. Leave the exact check and its limits as they
are.

## Decisions

Compute the limit once, as two transitions for each of the least pairs plus one, and use it in both
scans. A changed number of pairs then can't leave one of them behind.

## Risks / Trade-offs

More rows reach the exact check, which can take time on pictures full of stripes. Measure moving and
resting stripes and an ordinary film before and after.
