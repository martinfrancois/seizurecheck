# Design

## Context

The estimates of `memory.rs` come from peaks measured before the command had its parallel pass. That
pass starts only with spare memory and holds more to go faster.

## Goals / Non-Goals

The estimates cover what an analysis needs in one pass. Holding less memory is other work, issues 54
and 573.

## Decisions

Each figure is the highest peak measured in one pass, 10% higher, and a figure that is already higher
stays. ADR 0572 has the measurements and the options that lost.

## Risks / Trade-offs

A 3840 by 2160 file under all six rule sets needs 9.0 GB available in place of 8.0 GB to start.
`--memory-mb` still starts it.
