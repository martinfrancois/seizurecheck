# Design

## Context

The area limit of the broadcast rule sets is a share of the frame. The viewing condition so far
changes the windows of WCAG and Trace and the pattern band.

## Goals / Non-Goals

Say when a passing flash is large in the view. Changing a verdict, and weighing where in the view a
flash is, are non-goals.

## Decisions

- The limit is 0.006 sr, turned into a whole number of pixels when the analysis is set up.
- The area is the flash area of the verdict, per kind of flash.
- A warning whose frames overlap or touch a flash failure or a warning of the relaxed tier goes.

ADR 0533 records the options and the reasons.

## Risks / Trade-offs

Movement that seizurecheck counts as flashing draws the warning too.
