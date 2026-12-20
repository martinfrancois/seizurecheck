# Design

## Context

A pixel follows a stripe locally or across a shift of two samples. Its history records the
last critical step. A larger shift resets that history even if the stripe still overlaps
most of its previous position.

## Goals / Non-Goals

Recognise a displayed pulse with a larger shift while keeping the existing measures of
pattern area, pattern duration, and time between steps. Leave the separate tests for
turns and support unchanged.

## Decisions

Look up the previous stripe at the current midpoint. A stripe of equal width with a strict
majority overlap must include that midpoint. Check both ends at the proposed source and
require the same brightness at corresponding samples a pair away on both sides.
A single matching stripe can come from a pan over dissimilar stripes.

## Risks / Trade-offs

The match can miss pulses on irregular stripes. It cannot tell a displayed pulse apart
from a pan that produces the same pictures. Both count as changing.
