# Design

## Context

The analysis needs one frame format for the whole video. ADR 0563 enlarges pictures of one shape and refuses a
change of the shape.

## Goals / Non-Goals

Give a verdict where the shape changes, with each part failing as on its own. Changes of the colour tags or the
pixel format, and interlaced video, stay refused.

## Decisions

- The decoder stops at another shape with `ShapeChanges`. The command then finds the sizes with
  `picture_sizes` and starts again with `Options::picture_size` and `Options::other_shapes`.
- The command splits the rule sets by whether their area limits hold in a window, measures each group in its
  own frames, and joins the entries in one report.

ADR 0613 has the options and the reasons.

## Risks / Trade-offs

Such a file takes about twice the time under all six rule sets.
