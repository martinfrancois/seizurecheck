# Design

## Context

At open time FFmpeg gives the decoder any configuration the container states. For a bare
HEVC stream the evidence of profile 5 first arrives with a decoded frame.

## Goals / Non-Goals

Check every decoded HEVC picture when the stream lacks a configuration. Keep the existing
checks on configured streams. Applying Dolby Vision reshaping is outside this change.

## Decisions

Follow the two fields FFmpeg uses to infer HEVC profile 5. Read the header at the offset
FFmpeg supplies. Check the size before reading each part and leave the rest of the metadata
alone. ADR 0423 explains why the mere presence of metadata is insufficient.

## Risks / Trade-offs

Only metadata that FFmpeg decodes is available to this check. The generated fixtures put
the metadata on the last picture so that checking just the first one fails the test.
