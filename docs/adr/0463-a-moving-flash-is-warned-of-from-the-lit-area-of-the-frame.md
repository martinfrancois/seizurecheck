---
status: accepted
date: 2026-12-23
decision-makers: ["implementing coding agent, for issue 851, which martinfrancois asked for"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A moving flash is warned of from the lit area of the frame

Narrowed by [ADR 0465](0465-a-flash-that-moves-is-counted-over-the-whole-frame.md), under which a moving flash whose
changes overlap fails. Such a failure drops this warning as any luminance flash failure does, so the warning is left
for the moving flashes that the count does not find.

## Context and Problem Statement

The verdict counts how often each pixel changes where it is on the screen
([ADR 0045](0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md)). An object that flashes
while it moves can leave every pixel before the pixel has seen enough of the flashes. A patch over
30% of a 1920 by 1080 frame that moves 58 pixels a frame at 30 frames per second and flashes 7.5
times a second passes all six rule sets, and the same patch standing still fails all six
([issue 851](https://github.com/martinfrancois/seizurecheck/issues/851)). Every report names the
case as not checked, whatever the video holds
([ADR 0159](0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md)). How can
seizurecheck point at the videos in which it may matter, without a verdict on them?

## Decision Drivers

* The warning has to find a flash that never disappears, such as one between white and grey, and
  one over a picture that moves too.
* Harmless movement must draw it rarely: pans, credits, water, crowds.
* No verdict, failure or exit code may change. A reading of the standards for a flash that moves is
  [issue 300](https://github.com/martinfrancois/seizurecheck/issues/300).
* A two-hour film has to stay within the speed limit of `docs/performance-baseline.toml`.

## Considered Options

* Swings of the lit area of the frame
* Swings of the mean luminance of fixed regions
* Following the object

## Decision Outcome

Chosen option: "Swings of the lit area of the frame", because it found every generated moving flash
that covers more than its area, drew no warning on any of the 24 harmless clips of the reference
footage, and needs no region size and no path of an object.

How it works, for each rule set:

* A pixel turns up when its luminance has risen by the rule set's critical difference from its
  lowest since it last turned down, and turns down the other way round. This is the reading of a
  transition between turning points
  ([ADR 0325](0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md)).
* The lit area is the pixels that turned up less those that turned down, since the first frame. An
  object that moves lights as many pixels as it leaves, so the lit area stays the same. A flash
  changes it wherever the object is.
* A swing is a rise or a fall of the lit area by more than the area of the warning, up and down in
  turn. More swings within the counting window than the transition limit draw the warning: the
  same count as for the transitions of a pixel, seven where six are allowed.
* The area of the warning is the rule set's own limit where that is a share of the whole frame, so
  more than a quarter. WCAG 2.3.1 and the Trace Center 2024 proposal limit a share of a window,
  about 1% of a 1920 by 1080 frame. Two harmless clips have more than six swings of 1%, so these
  two rule sets warn from more than a tenth of the frame on, and from their own limit on where that
  is larger.
* Where the pixels that turned more often than the transition limit themselves are over that area,
  the count behind the verdict has seen the flashes, whatever it made of them, and there is no
  warning. This leaves out flashes that ISO 9241-391 merges into steady light. A warning that
  begins and ends within a second of a luminance flash failure of the rule set goes too, because a
  counting window that close holds flashes of the failure. Two clips of real flashing drew such a
  warning, half a second longer than their failure. A warning that reaches further stays, so a
  short failure hides no long passage. Flashes that pass through the relaxed tier of the NHK/JBA
  guideline drop the warning in the same way, because the rule set already warns of that passage.
* The lit area is measured on a sample: one pixel in each cell of a grid, 2,048 or more for a
  frame that has as many. The place inside a cell differs from cell to cell, so a fine regular
  pattern can't line up with the grid. The places are the same in every run. Each sample stands for
  its cell, so only the cells that the edge of an object crosses can be read wrong. Eight times
  as many samples gave the same warnings on all footage and cost several times as much.

The warning is added once the failures are final, so it can alter no verdict. A change that only adds
a kind of warning like this one keeps the analysis version of each rule set and pins the new digests
of the results.

The warning is of the third kind that
[ADR 0150](0150-a-warning-is-a-risk-the-text-names-without-a-limit-or-a-finding-the-check-cannot-judge.md)
allows: the check found something over a limit that it does not count. Its clause is the one of the
rule set's flash limit. Its name says "possible", because areas lit in turn with a dark moment
between them change the lit area in the same way. The frames of three lights in turn and of one
light that jumps between three places are identical, so no method can tell them apart.

### Consequences

* Good, because a pass with such a flash now names its time. The core also gives the rectangle around
  the flashing. The reports leave it out, as for every other warning.
* Good, because the stage is independent of the counting stages, so no fast path of the verdict
  changes.
* Bad, because a flash over less than the area of the warning draws none, and neither does one
  whose change another movement balances at the same moment. The line under "not checked" stays
  for these.
* Bad, because the area of WCAG 2.3.1 and the Trace proposal is ten times their own limit.
* Bad, because a strong flash on a moving object draws no warning of its own under the NHK/JBA
  guideline where it comes within a second of flashes in the relaxed tier. The warning of the
  relaxed tier still names the passage.
* Bad, because a flash that only changes colour, such as red against a grey of the same luminance,
  leaves the lit area as it is.
* Neutral, because an object with a texture turns only where the texture changes enough. Such a
  patch over 30% of the frame reached the tenth and not the quarter.

### Confirmation

`crates/seizurecheck-core/tests/flash/moving_flash_warning.rs` holds the generated videos, both
sides of each area and of the count, and the comparison of single frames, batches and threads.
`crates/seizurecheck-cli/tests/findings.rs` reads the warning from every report.

## Pros and Cons of the Options

### Swings of the lit area of the frame

Count how often the area that is lit goes up and down over the area limit, as above.

* Good, because movement cancels out, however fast or large the object is.
* Good, because the area limit applies to it directly.
* Bad, because the whole frame has one lit area, so two objects that flash in opposite phase
  cancel out.

### Swings of the mean luminance of fixed regions

Divide the frame into regions, count the flashes of each region's mean luminance, and add up the
regions over the limit. The
[fourth motion attempt](../research/motion-fourth-attempt.md#reading-b-the-region-added-to-the-pixel)
measured it for a verdict.

* Good, because it says in which region the flash is.
* Bad, because steady stripes that move change the mean of a region too: over 160 pixel stripes
  that move, regions over the whole frame counted as flashing.
* Bad, because the count depends on the size of the regions, which no text gives.

### Following the object

Find the moving object from frame to frame and count its changes along its path, as detectors for
blinking lights on vehicles do.

* Good, because it could say which object flashes, and tell it from lights in turn where the
  object stays visible.
* Bad, because the object disappears at each flash to black, which is the common case, and its path
  has to be guessed there.
* Bad, because estimating motion costs far more than the count itself.

## More Information

### Measured on 2026-12-23

* The 29 files of the [real footage](../reference-set/real-footage.md), 24 harmless and 5 that
  flash: the JSON report of every file gives the digest pinned on the base revision once its
  `schema_version` reads 2.0 again, so every verdict, failure and earlier warning is the same and
  no file draws the new warning. Where the lit area of the five swings that often, the rule set
  already fails for the same passage.
* In a prototype of the same measure, no harmless clip had more than 2 swings of a quarter or of a
  tenth of the frame in a second, against the 7 that draw the warning. At 1% of the frame,
  `dog-cart-1947-4x3.mpg` had 25 and `car-park-portrait-25fps.mpg` had 8, which is why the windowed
  rule sets warn from a tenth on.
* The Trace Center's test videos: every digest of the results is the one of the base revision once
  the new warning is left out of the digested text, so no analysis version changes
  ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)). Three videos draw the
  warning under ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline:
  `broadcast_30fps_inf01/f002c015_f001cs012`, `broadcast_30fps_inf02/f006tc03_f001ico03` and
  `broadcast_30fps_inf02/f007ty03_f006ics03`. In each, two areas flash at different moments. The lit
  area of the frame changes more than six times in a second while no more than a quarter of the
  pixels sees that many, and the Trace Center expects a pass.
* The clips of issue 851: the moving patch draws the warning under all six rule sets, between black
  and white and between grey and white. The same patch lit steadily draws none, and standing still
  it fails without the warning.
* The stage takes about 0.4% of the time of a 1920 by 1080 frame under all six rule sets and 0.6%
  under Ofcom alone, and less than 0.5 MB
  ([Performance](../performance.md#the-lit-area-of-the-frame)).

[ADR 0462](0462-a-moving-flash-is-counted-by-linking-changes-that-overlap.md) proposes a count that
fails a moving flash whose changes overlap by more than half. It changes no verdict until it is
built. This warning needs no overlap, so it also names an object that moves further between two
flashes, and it can't tell a moving flash from lights in turn, which is why it stays a warning.

Look at this again when that count is built, because a flash it fails then needs no warning, or when a
harmless video other than the three test videos above draws the warning.
