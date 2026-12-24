# Design

## Context

FFmpeg hands the profile of a WebP on as side data of the stream, also one that the header does not announce,
and drops one after the pictures. Of an AVIF it hands on the last `prof` box and ignores `rICC`. It derives no
colour tags from either.

## Goals / Non-Goals

Give an image the colours its profile states, or no verdict. Profiles in ordinary video files, and
profiles other than the two that ADR 0424 recognises, are outside this change.

## Decisions

- seizurecheck reads the profile of both containers itself, so that it finds each contradiction.
- One function decides for the primaries and the transfer function, and the rule for untagged images fills
  in what is still missing. ADR 0611 has the reasons.
- The tags of the first frame stay as FFmpeg gives them for the check that later frames state the same.

## Risks / Trade-offs

An sRGB profile in other bytes is refused, as in a PNG.
