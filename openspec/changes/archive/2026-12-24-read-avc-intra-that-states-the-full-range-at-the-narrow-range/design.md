# Design

## Context

ADR 0505 keeps whether the first slice uses a set FFmpeg made up. The header of an MXF file is already read
for what its picture descriptors say.

## Goals / Non-Goals

Do not follow the full range that AVC-Intra states, and keep that of every other H.264 stream. Finding
AVC-Intra in copies that lost the name of the format is out of scope.

## Decisions

The reader keeps what the set of the first slice says about the range, and whether it is one of FFmpeg's
table. The container names the format by the sample entry or the label. One type tells the command which of
the two cases it has, so a stream cannot be both.

## Risks / Trade-offs

A recording made at the full range on purpose is measured wrong where its container states no range. ADR
0506 holds the evidence and the other options.
