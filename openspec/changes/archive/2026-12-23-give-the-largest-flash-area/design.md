# Design

## Context

Every frame's pixels over the count limit are counted already, for the area limit. The number is
dropped where it is within the limit.

## Goals / Non-Goals

Give the number for the rule sets that measure the whole frame. A series over time and the window of
WCAG 2.3.1 are non-goals.

## Decisions

- Each kind of flash of a rule set keeps its largest area over the reported frames and the first
  frame that had it. Joined readings keep the larger one.
- The result leaves out an area over the limit and one of a kind with a failure.

ADR 0531 records the options and the reasons.

## Risks / Trade-offs

The area of red flashes that only a gradual reading finds is not known below the limit.
