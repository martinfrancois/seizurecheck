## Context

FFmpeg seeks to a missing MXF footer and then decodes the surviving essence without a fatal
error. The footer offset is an independent statement of a required location.

## Goals / Non-Goals

Check the header's footer statement with bounded reads. Do not parse picture essence or rebuild
MXF indexes. A footer check does not detect arbitrary same-length replacements of essence.

## Decisions

Read at most the permitted run-in and one header to locate the first partition. Decode the
partition's BER length with checked arithmetic. Read the footer pack at the stated offset
relative to that header. Require its kind, self-offset and full payload to fit. Reuse the
existing damage and unstated-length results. ADR 0242 records the alternatives.

## Risks / Trade-offs

A zero header footer offset does not establish completeness, even if another partition later
states a footer. Reporting unstated length is conservative for that layout. The check leaves
metadata relationships and index contents to FFmpeg.

## Migration Plan

No schema change. Existing callers already handle damage and unstated length.

## Open Questions

None for the stated-footer check.
