# Design

## Context

Under a size shown at, the pattern band takes its fine end from the scale of the direction that
holds fewer pixels per CSS pixel and its coarse end from the one that holds more, and a stripe
period's two figures in cycles per degree come from the same two scales (ADR 0370). The JSON
report has the shown size and the frame size, so the report crate can tell a stretched picture
from one of the frame's own shape without new fields.

## Goals / Non-Goals

Say in the HTML report and in the schema's descriptions that the figures are bounds on a
stretched picture. Measuring the stripes' direction to give exact figures is out of scope; the
pattern model does not keep it.

## Decisions

The picture is stretched when the shown width times the frame's height differs from the shown
height times the frame's width, compared in whole numbers. The HTML report then adds one
sentence after the figures. The nearest figure is a lower bound because it uses the smaller
scale, and the farthest an upper bound because it uses the larger. The schema's descriptions
say the same. `Failure::pattern_found_in_words` takes the viewing condition and the video, the
two things the words now depend on.

## Risks / Trade-offs

A program that calls `pattern_found_in_words` must pass the two arguments. The terminal summary
gives no stripe period, so it needs no change.
