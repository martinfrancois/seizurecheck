---
status: accepted
date: 2026-11-18
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Follow the rows of a turned dot lattice

Narrowed by [ADR 0285](0285-measure-rows-inside-a-held-dot-rectangle.md), which also tests an enclosed rectangle in a held picture.

## Context and Problem Statement

The four scan directions miss stationary black and white dot rows at 12 degrees in a full HD
frame. Ofcom Annex 1 (2017), paragraphs 5 and 5.1, and ITU-R BT.1702-3, Annex 1, Guideline 2,
include rows of repeated elements regardless of orientation. On this lattice there are more
than eight pairs, also enough under the provisional ISO reading of clause 5.3.1. NHK/JBA uses
ITU-R's numbers under ADR 0093. How should the detector recognize the rows?
[Issue 246](https://github.com/martinfrancois/seizurecheck/issues/246)

## Decision Drivers

* The direction must come from the picture. Rotation and phase do not change these rules.
* The pattern area, time on screen and checkerboard exclusion still apply.
* Each direction in the ordinary scan already requires a chain sample per pixel.

## Considered Options

* Follow a measured square lattice
* Add fixed scan directions

## Decision Outcome

Chosen option: "Follow a measured square lattice", because repetition in two dimensions lets
the detector distinguish separated elements from a grating before it joins them into rows.

### Consequences

* A matching frame needs one extra luminance plane, four bytes per pixel, shared between detectors.
* The detector checks two-tone lattices that fill the frame, with a pitch of up to 32 pixels.
  A picture with shading, compression noise or only a patch of turned dots still relies on the
  ordinary scan. The thresholds describe the detector's coverage, not limits in a standard.

### Confirmation

The core pattern tests include the 12-degree fixture at pitches of 20 and 7 pixels, three
other pitch and phase combinations, and a slanted grating whose stripes would disappear if
treated as dots. The synthetic set also includes noise, checkerboards and closely spaced
large dots.

## Pros and Cons of the Options

### Follow a measured square lattice

Test each proposed displacement and its perpendicular on a 64 by 64 patch. A full pitch should
repeat the foreground. Half a pitch should put the foreground into gaps along the axes and at
the center of the cell. Require the same result in patches covering the frame. This avoids
inferring a full-frame pattern from a small patch in the middle.

At pitch 7 and 12 degrees, shifting by (7, 1) changes 243 of 1,397 foreground samples in the
two overlapping copies of the center patch. A fixed one-sixth tolerance rejects this shift.
Even ordering the remaining shifts by length picks (12, 10), which joins dots on different
rows. The repeat test allows a mismatch fraction of up to two divided by the larger absolute
shift component, capped at one half, when this exceeds one sixth. For half-pixel gaps it
checks the equally near pixels. The seven-eighths gap threshold still applies on both axes
and both diagonals.

Among nearby integer displacements of either slope, choose the one with the lowest combined
mismatch on the two axes. For a major-axis component of ten pixels or less, fit a
quarter-pixel pitch against shifts of one through four lattice periods. The 7-pixel fixture
gives (6.75, 1.5). For each of the four quarter-period samples along a row, choose the
equivalent site within two pitches on either side that falls nearest a pixel center.

* Good, because both dark dots and light dots give the same geometric evidence.
* Bad, because a frame can contain clear rows that do not repeat on a square lattice.

### Add fixed scan directions

Scan more families of parallel lines and keep their chains for the frame map.

* Bad, because another finite set still misses rows between its directions.
* Bad, because each extra direction adds work on ordinary footage and its own chain plane.

## More Information

A separate check rendered 42 full-frame lattices at 640 by 360. It crossed angles of -36, -23,
-8, 8, 13, 29 and 38 degrees with pitches of 14, 19 and 26 pixels and two subpixel phase offsets
along both axes. Each dot's diameter was half its pitch. All 42 gave stationary failures under
all four rule sets. With the same angles and phases, all 140 cases at integer pitches 4
through 13 gave four stationary failures. At pitch 3 (dots 1.5 pixels wide), both phases
at −23 degrees missed under all four rule sets. The other twelve pitch-3 cases gave four
stationary failures.

Before the fine-pitch correction, the release build of the `pattern_speed` example, with the
12-degree fixture added as a picture, ran 10 full HD frames on four threads. The fastest of
three alternating runs gave the following times for the pattern check alone. Other tests
shared the host during measurement. These measurements describe that initial implementation.

| Picture | Before, ms/frame | With the lattice test, ms/frame |
| --- | ---: | ---: |
| Turned dots | 124.3 | 153.8 |
| Uniform grey | 78.9 | 83.7 |
| Binary noise per pixel | 179.2 | 182.6 |

After the fine-pitch correction, three alternating runs compared the preceding lattice build
with the combined dot and pulse changes. Each run used ten full HD frames on four threads.
The median pattern-check times were as follows. This comparison includes the concurrent pulse
changes and does not isolate the cost of the fine-pitch correction or measure the pitch-7 case.

| Picture | Before fine-pitch correction, ms/frame | Combined changes, ms/frame |
| --- | ---: | ---: |
| Turned dots, pitch 20 | 36.5 | 37.8 |
| Uniform grey | 13.2 | 15.5 |
| Binary noise per pixel | 48.9 | 51.5 |
