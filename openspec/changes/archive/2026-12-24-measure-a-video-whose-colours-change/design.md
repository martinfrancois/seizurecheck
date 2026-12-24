# Design

## Context

The analysis takes one colour description for a video. Converting saturated colours between two sets of
primaries can lose or gain a red flash.

## Goals / Non-Goals

Give a verdict where the colours change, with each part failing as on its own. Interlaced video and a change of
the transfer function stay refused.

## Decisions

- The decoder converts each picture to `Options::colours` and lists the parts with `colour_parts`.
- The command runs the analysis once for each description and drops what lies only in converted parts.
- The report joins the results of the runs for each rule set.

ADR 0614 has the options, the measurements and the reasons.

## Risks / Trade-offs

Two descriptions take about twice the time. A flash across a change is measured with one side converted.
