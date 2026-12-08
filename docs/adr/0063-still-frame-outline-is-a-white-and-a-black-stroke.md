---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The outline on a still frame is a white and a black stroke

## Context and Problem Statement

The HTML report outlines the flash area on each still frame
([ADR 0027](0027-command-defaults-exit-codes-and-report.md)).
[ADR 0028](0028-html-report-follows-the-owners-ui-standards.md) asks for 7:1 contrast and says the
outlines must be checked too. But the outline is drawn on the video's pixels, which can be any
colour, and no single colour reaches 7:1 against every colour: against a mid grey of relative
luminance 0.18, white and black each reach only about 4.58:1. How is the outline drawn so that a
reader sees it on any frame?

## Decision Drivers

* The outline must be visible on any frame, light, dark or coloured.
* It must not hide the flash area it marks.
* It must look the same in the light and the dark theme, since it sits on the frame, not the page.

## Considered Options

* A white stroke beside a black stroke
* One colour from the theme
* A colour computed from the pixels under the outline

## Decision Outcome

Chosen option: "A white stroke beside a black stroke", because against any pixel one of the two
strokes reaches at least the square root of 21, about 4.58:1, which is more than any single colour
guarantees and above the 3:1 that WCAG 2.2 Success Criterion 1.4.11 asks of graphics. The two
strokes differ from each other by 21:1, so the edge between them shows on any frame.

The outer stroke is white and 4 pixels wide; the inner black stroke is 2 pixels wide and drawn
over it, both at that width whatever the frame's display size. This falls short of the 7:1 of
ADR 0028 for the outline alone, and only there; every colour drawn on the page still reaches 7:1.

### Consequences

* Good, because the outline shows on every frame with one rule and no image processing.
* Good, because the stroke widths don't change with the frame's display size.
* Bad, because the outline's contrast against the frame is 4.58:1 at worst, not 7:1.
* Bad, because the strokes cover a few pixels at the edge of the flash area.

### Confirmation

The unit test `one_stroke_of_the_outline_stands_out_against_any_pixel` in
`crates/seizurecheck-report/src/html/palette.rs` checks a grid of sRGB colours against both strokes.

## Pros and Cons of the Options

### A white stroke beside a black stroke

A 4-pixel white stroke with a 2-pixel black stroke drawn over it.

* Good, because one stroke stands out wherever the other doesn't.
* Bad, because two strokes are wider than one.

### One colour from the theme

One stroke in a palette colour, such as the fail colour of the theme in use.

* Good, because it matches the page.
* Bad, because a frame of that colour hides it entirely.

### A colour computed from the pixels under the outline

The crate reads the pixels under the outline and picks the colour with the most contrast
against them.

* Good, because it could reach 7:1 on most frames.
* Bad, because a frame with light and dark pixels under one outline still defeats one colour, and
  the computation is code that has to be tested for every case.

## More Information

The colours are `OUTLINE_OUTER` and `OUTLINE_INNER` in
`crates/seizurecheck-report/src/html/palette.rs`.
