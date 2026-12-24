# Design

## Context

ADR 0424 compares a digest of the whole profile with two known ones.

## Goals / Non-Goals

Recognise each profile that means sRGB or Display P3. Measuring other colour spaces is not a goal.

## Decisions

- `icc::primaries` reads the primaries and the curves and compares them.
- The powers come from `libm`, so each platform gives the same answer.

ADR 0618 has the options, the measurement and the reasons.

## Risks / Trade-offs

The measured light can differ from what the profile states by half a step of 8 bits.
