# Design

## Context

The two-row level cache rotates in `keep`, after `stripe_level` already reads a predecessor.
At column zero the map and level buffers therefore refer to different rows.

## Goals / Non-Goals

Correct that association while preserving stripe matching, level arithmetic, pulse thresholds
and band isolation. No new interpretation, threshold, decoder change or endpoint-mark cache.

## Decisions

Call a shared row-advance helper before lookup in `of` and before recording a skipped pixel in
`skip`. Retain cached stripe levels rather than recomputing each stripe interior per pixel.
ADR 0272 records the alternatives and bounded evidence.

Raise ITU-R/Ofcom/ISO 28 to 29 and NHK/JBA 27 to 28, including literal version tests and PINNED
version tuples. Keep WCAG 13, Trace 12 and every digest hash unchanged. Existing footage records
keep the versions actually measured until a new run supplies evidence.

## Risks / Trade-offs

The corrected level feeds pulse detection. Six public fixtures have identical detailed results
before the version bump, but do not establish universal verdict equivalence. Ordinary checks,
affected pulse/range controls and review remain required before merge. Release qualification
remains tracked by [issue 245](https://github.com/martinfrancois/seizurecheck/issues/245).
