# Design

## Context

FFmpeg attaches the profile bytes to the first picture of an animated PNG. It
supplies colour tags instead when the file has a higher priority `cICP` chunk.

## Goals / Non-Goals

Use the stated colours in the existing report. Keep ICC support limited to two
verified profiles. No new colour conversion or general ICC reader is needed.

## Decisions

Check the complete decompressed profile before saving the first frame's tags.
Keep the PNG name for the refusal only. ADR 0424 records the profile selection.
The animation retains the resolved tags. Independent PNG pictures keep the
checks of ADR 0196.

## Risks / Trade-offs

A different export of the same colour space needs verification before it gets
a verdict. The refusal tells the reader which profile the PNG names.
