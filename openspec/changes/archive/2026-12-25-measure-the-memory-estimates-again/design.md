# Design

## Context

Each estimate holds the highest peak measured, 10% higher. Version 0.7.0 removes part of the memory
behind those peaks, and the Trace proposal alone was over its second estimate.

## Goals / Non-Goals

The estimates describe the program as it is. How they are put together does not change.

## Decisions

All figures come from one series of measurements, because a smaller figure for the flash maps changes
what is left for every other figure. ADR 0576 has the peaks and the options that lost.

## Risks / Trade-offs

A clip that nobody measured can hold more than the estimate. The margin of 10% stays.
