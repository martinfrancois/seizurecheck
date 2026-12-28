# Proposal

## Why

Since version 0.7.1 the JSON report can hold three fixed values that its schema didn't have. Its `schema_version` is
still 4.0. A program that checks such a report against the schema of 0.7.1 refuses it, and the version doesn't
say why.

## What Changes

- `schema_version` goes from 4.0 to 4.1, once for all additions of version 1.0.0.
- The descriptions of the three values say that they are in the report since 4.1: `interlaced` in `video.scan`, and
  `picture_header` and `coded_order` in `presentation.field_order_origin`.
- The descriptions of `video.dropped_pictures` and `video.colour` say what they hold for VVC and where the colours
  change.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `report`: the version a report states.

## Impact

A program that stops at another major number goes on reading the report. One that compares the whole version with
4.0, or validates with a stored schema of 4.0, needs the schema of 4.1. No verdict changes.
