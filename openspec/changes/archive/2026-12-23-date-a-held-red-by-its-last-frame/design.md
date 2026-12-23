# Design

## Context

Under Ofcom Annex 1 and ISO 9241-391 the count of red changes between turning points is put off
([ADR 0403](../../../../docs/adr/0403-lazy-red-share-certification-for-whole-frame-cohorts.md)).
A cheaper check first proves for each frame that the count cannot be higher there. The proof reads
only pairs of frames between which enough pixels change.

## Goals / Non-Goals

Make the proof hold when areas that turn together have held their colours for different times. Leave
the count, the area limit and the cost of the check as they are.

## Decisions

The proof dated a held colour by the first frame that shows it, while the count takes the last. On
that first frame another area can still be on its way, so too few pixels change between the pair of
frames, and the proof left the change out. Areas that turn on the same frame share the last frame
of their holds, so the proof now takes that one.

## Risks / Trade-offs

The proof fails on more frames of such videos, which then get the exact count. That takes longer
on these videos alone.
