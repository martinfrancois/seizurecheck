# Design

## Context

The decoder fills in missing colour tags by the pixel format and the height. It already knows which
files are animated images, because it repeats those as a loop.

## Goals / Non-Goals

Give an animated image the colours a browser gives it. An ICC profile in a WebP or an AVIF is not read
and is outside this change.

## Decisions

- `Medium` names whose rule applies, and the file reader sets it from the check that finds animated
  images. ADR 0562 has the values and their sources.
- A single picture keeps the rule by the samples. It gets no verdict, so its colours decide nothing.

## Risks / Trade-offs

An AVIF made from a television video without its tags is measured as sRGB, as a browser shows it.
