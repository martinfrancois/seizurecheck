---
status: accepted
date: 2026-11-18
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Follow the verified dot row for coherence

## Context and Problem Statement

At 71fcb9ed, the lattice test recognizes the full-frame dots at pitch 3 and -23 degrees.
Both reported phases still produce no stationary failure. The frame map compares polarity
with a neighbour perpendicular to its chosen scan direction. Between scan directions this
neighbour crosses the fine rows, so coherent rows lose their connected area.
How should a verified lattice supply the neighbour for its coherence test?
[Issue 246](https://github.com/martinfrancois/seizurecheck/issues/246)

## Decision Drivers

* Both reported phases need stationary failures under all four pattern rule sets.
* Noise, checkerboards and patterns below the area limit retain their expected verdicts.
* The lattice qualification already checks both repetition and gaps throughout the frame.

## Considered Options

* Compare one verified lattice pitch along the dot row
* Refine the projection's fractional pitch and sample sites
* Lower the coherence threshold

## Decision Outcome

Chosen option: "Compare one verified lattice pitch along the dot row", because that
translation follows the row the lattice test has identified.

### Consequences

* The dot projection returns its integer row displacement with the luminance plane.
  The frame map tries that displacement when its ordinary coherence neighbour
  does not agree.
* The neighbour must still hold a strong chain of the same polarity in the same scan direction.
  The seven-tenths coherence threshold and the checkerboard test still apply.
* Pictures that fail lattice qualification use the ordinary scan-normal neighbour.
* A translated neighbour outside the frame supplies no additional agreement.

### Confirmation

The public-Analyzer tests in tests/pattern/fine_dots.rs hold both phases for one second.
They require four stationary failures, check nearby pitches and reversed polarity, and
require passes for the same fine dots below the stationary area limit. The existing warning
and shape tests cover noise, checkerboards, gratings and area boundaries.

## Pros and Cons of the Options

### Compare one verified lattice pitch along the dot row

Carry the displacement from the full-frame lattice qualification to the frame map.
Use it to find an additional neighbour on the same row when checking polarity and chain
strength. Keep agreement established by the ordinary neighbour.

* Good, because the same geometry that qualifies the picture guides the coherence check.
* Good, because the decision adds no search or per-frame image allocation.
* Bad, because an integer displacement still approximates a fractional pitch. Replacing the
  ordinary neighbour lost detection at eight of the fourteen tested pitch-3 cases. Keeping
  the ordinary check and using the verified pitch as a fallback preserves those cases.

### Refine the projection's fractional pitch and sample sites

Fit the pitch in sixteenths of a pixel over longer translations and sample more sites close
to the fitted row.

* Bad, because both reported phases still gave zero stationary failures in this experiment.
  Even an ideal continuous grating at the same angle and pitch failed the coherence check.
  [Issue 255](https://github.com/martinfrancois/seizurecheck/issues/255) tracks that ordinary-scan limit.

### Lower the coherence threshold

Accept tiles with fewer agreeing strong-chain neighbours.

* Bad, because the existing threshold excludes noise and applies beyond verified lattices.

## More Information

On the reported 640 by 360 frames, both phases select the integer displacement (3, -1).
The regression returned stationary-failure counts [0, 0] before the change and [4, 4]
after it. The two lattice-coordinate phases are (371, 5811) and (6598, 2013), in units
of 1/1024 pixel, with basis (943, -400), pitch 3072 and dot diameter 1536.

A separate public-Analyzer check tested seven angles, -36, -23, -8, 8, 13, 29 and
38 degrees, fourteen pitches, 3 through 14 plus 19 and 26, and the two phases above.
All 196 combinations produced four stationary failures after the change. This includes
the original 42 held-out cases at pitches 14, 19 and 26.

Release builds of 71fcb9ed and this change ran the same pattern-speed measurements on
four threads, ten frames per picture, alternating three times on a shared host. Median
pattern-check times in ms/frame were 9.4 and 10.5 for the fine dots at 640 by 360.
At 1920 by 1080 they were 64.4 and 63.1 for 12-degree dots at pitch 20, 28.7 and 27.3
for uniform grey, and 81.0 and 81.0 for binary noise.
