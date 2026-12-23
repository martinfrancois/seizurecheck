# Design

## Context

`crates/seizurecheck-cli/src/quantity.rs` reads the lengths of `--screen` and `--distance` and the
CSS pixels of `--shown-at`: numbers, then a unit.

## Goals / Non-Goals

**Goals:** the limit is read by the same parser and refused with the same words.

**Non-Goals:** binary units and lower case. Both can be added later without breaking anything.

## Decisions

- Memory is one more unit type of that parser. The bytes come from integer arithmetic, so a value
  reads the same on every platform.
- The value a message suggests is the estimate rounded up to whole gigabytes.

## Risks / Trade-offs

- A script with `--memory-mb` ends with exit code 3 and a message about an unknown option. The
  commit has a breaking change note.
