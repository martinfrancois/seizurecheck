# Design

## Context

ADR 0611 reads the profile of an animated WebP or AVIF.

## Goals / Non-Goals

Read the profile of an MP4 or MOV video by the same rule. Reading more profiles is not a goal.

## Decisions

- `icc_profile_of` no longer looks at the major brand of the file.
- The search in a sample entry passes over the palette of a MOV file. It ends where no box fits, unless the type
  `colr` stands in what is left.

ADR 0617 has the options and the reasons.

## Risks / Trade-offs

A video with an unknown profile loses its verdict.
