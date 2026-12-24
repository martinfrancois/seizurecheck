# Design

## Context

ADR 0222 holds other containers against the length they state. FFmpeg passes over the one in a WebP header.

## Goals / Non-Goals

Refuse a cut animated WebP. A still WebP gets no verdict anyway.

## Decisions

- `webp::statement` compares the header with the length of the file, and reads the chunks when the file is longer.

ADR 0615 has the options and the reasons.

## Risks / Trade-offs

A whole file with a wrong length in its header is refused.
