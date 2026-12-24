# Design

## Context

The schema comes from the Rust types. serde left nine fields out when they had no value, and schemars called every
field that can be null optional.

## Goals / Non-Goals

One meaning for each word and one form for each kind of value. The HTML report and the summary do not change.

## Decisions

- `CountStretch::until` replaces `CountStretch::end` in the report crate. The core keeps its own name.
- No field is skipped, and the schema is generated for what is written, so it requires every field.
- Two tests read the schema: one finds a field that is not required, one a fixed value with another spelling.

ADR 0631 records the options and the reasons.

## Risks / Trade-offs

Every report grows by a line for each field without a value.
