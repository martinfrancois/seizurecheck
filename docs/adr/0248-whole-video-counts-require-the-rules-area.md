---
status: accepted
date: 2026-11-18
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Whole-video counts require the rule's area

Narrowed by [ADR 0532](0532-a-failure-reports-its-highest-count.md): a count at capacity is tallied
on, and is a lower bound only where the tally can miss runs.

## Context and Problem Statement

[Issue 33](https://github.com/martinfrancois/seizurecheck/issues/33) asks for transition counts
throughout passing videos. ADR 0110 mapped failures because the core retained no count
timeline. A per-pixel maximum would imply a flash count even when too few pixels changed.

## Decision Drivers

- Counts below the limit describe the same area qualification as the judgement.
- Reporting preserves verdicts, admission, run merging, tiers and pacing.
- Retained per-pixel history stays bounded.

## Considered Options

- Chart the largest count at any pixel
- Retain every transition to report uncapped counts
- Reuse bounded run rings and the existing area qualification

## Decision Outcome

Chosen option: "Reuse bounded run rings and the existing area qualification".

On each analysed frame, find the largest retained count supported by
enough pixels in the rule's whole-frame region or densest viewing window. Under Trace,
each transition has already passed area admission. Scene changes use their admitted run
counter. The time window and applied readings are those used for the judgement.

A count at capacity is a lower bound even when its true value equals capacity. Lower values
are exact. NHK luminance uses its relaxed count limit plus one; red uses the ordinary limit
plus one. Counts alone do not predict tier, strength, duration or pacing decisions.

Store nonzero stretches per kind, coalescing adjacent equal counts. Counts apply on frame
starts until the next frame, clipped to reported frames. They do not predict subframe expiry.
A stated video end closes the final stretch; without one, end at the final frame's start.
Schema 2.8 adds `lower_bound` to count stretches. HTML names saturation and qualifies the
highest count with "at least" whenever any series saturates.

A requested range includes frames starting exactly at its end, as the analysis already does.
Clip count stretches to that end, rounded up to a frame-time-base tick. A count first reached
at the endpoint has a zero-duration stretch. The mapped end is clipped exactly as described below.

The CLI clips the mapped end to the exact requested fraction before report validation,
so an endpoint between frame-time-base ticks does not extend the chart outside the range.

This supersedes only ADR 0110's temporary failure-only chart decision. Failure measurements
remain lower bounds. No verdict rules or analysis versions change.

The count search reuses the ordinary failure's area qualification within the same rule,
kind and arrival when the measured run count equals the reporting cap. This includes the
same area limit and viewing window. A qualifying cap ends the search; a rejected cap bounds
it below that count. No qualification is shared across rule sets or frames. NHK luminance
keeps its eleven-count search because its ordinary seven-count area does not prove saturation.

### Consequences

- Passing videos show how close area-qualified counts came to the count limit.
- Count queries add area scans, and window rules require window searches.
- Charts intentionally omit isolated-pixel counts below the area requirement.
- Counts above retained capacity remain unknown beyond their lower bound.

### Confirmation

CLI regressions check a passing six-transition rise and fall, isolated-pixel rejection,
saturation and range clipping. Existing verdict tests and report tests check that reporting
has not changed failure decisions. Schema and example pins come from generated output.

## Pros and Cons of the Options

### Chart the largest count at any pixel

Use the highest per-pixel run count without an area test.

- Requires fewer area searches.
- Misrepresents an isolated pixel as an area-qualified count. Rejected.

### Retain every transition to report uncapped counts

Keep all transitions in the counting window, including those above the failure limit.

- Gives exact counts above the failure limit.
- Adds history the verdict does not need and expands this reporting change. Rejected.

### Reuse bounded run rings and the existing area qualification

Query each retained run count through the existing area or viewing-window test.

- Preserves the counting and admission decisions already used for verdicts.
- Gives exact below-capacity counts with explicit lower bounds at capacity.
- Adds area scans and viewing-window searches on passing frames.
