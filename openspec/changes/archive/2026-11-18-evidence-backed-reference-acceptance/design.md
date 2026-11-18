# Design

## Context

The existing Trace tests already enforce an exact disagreement ledger and pinned actual outcomes.
The acceptance policy must distinguish source contradictions from unsettled interpretations while
leaving those tests and the original CSVs intact.

## Goals / Non-Goals

The goal is evidence-backed reference resolution with the original four-gate structure. This
change does not alter the detector, choose a new timing interpretation, update any result pin or
claim the remaining release gates are met.

## Decisions

ADR 0256 owns the policy. Historical ADR bodies stay intact, with superseding or narrowing notes.
A case ledger carries the source calculations and exact video/rule identities. Releasing links
that evidence and states what remains open. Agent testing guidance keeps future changes from
turning exception entries into blanket acceptance. Existing public-API regression checks protect
the recorded differences; a documentation-string test would add no evidence.

## Risks / Trade-offs

A source-conflict exception can hide an error if its evidence is circular. The ledger therefore
records independent source calculations and retains original expected answers. Timing cases need
a separate rule-specific decision, even though an accepted ADR already describes the applied
reading. No external adjudication is claimed or required to write honest criteria.
