---
status: accepted
date: 2026-11-20
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers]
---

# Count synchronized single-channel red excursions

Narrowed by [ADR 0291](0291-wcag-red-transitions-run-between-turning-points-of-the-red-share.md), which adds a count of red transitions between turning points of the red share beside this one. Legs along different components, or around a frame that changes two components, can now fail WCAG under that count.

## Context and Problem Statement

At 120 frames per second, a full-field sRGB oscillation between red and magenta passes the
sampled red test when each leg takes 16 frames. The endpoint distance is 0.2419 in CIE 1976
UCS. Even samples nine frames apart are at most 0.1368 apart. Relative luminance changes
by only 0.0722. The clip completes 3.75 cycles per second.
[WCAG 2.2, flash threshold definition and notes](https://www.w3.org/TR/WCAG22/#dfn-general-flash-and-red-flash-thresholds)
specifies successive extrema and a chromaticity distance. It supplies no duration limit on a leg.
[The red trajectory investigation](https://github.com/martinfrancois/seizurecheck/issues/181)
also covers paths with turns in two chromaticity dimensions.

## Decision Drivers

* Count repeated red excursions with observable endpoints and direction.
* Keep the same participants through enough opposing changes in one viewing window.
* Preserve individual decisions on sampled flashes, including a burst following a gradual fade.

## Considered Options

* Count synchronized single-channel excursions independently
* Combine sampled and single-channel events at each pixel
* Count each pixel's slow events on its own dates
* Retain only sampled comparisons

## Decision Outcome

Chosen option: "Count synchronized single-channel excursions independently", because it identifies
the full-field oscillation and excludes two small areas flashing in succession.

With two linear-light components fixed, each UCS coordinate is a ratio of affine functions
of the third with a common positive denominator. The locus is a straight line between its
endpoints and its direction does not reverse on a monotone leg. Red share is monotone too.
An endpoint with zero light supplies no chromaticity for this proof. The sampled reading
keeps its established red-against-black decision.

Track the start of each leg at the last sample before movement in its direction. On crossing
the saturated-red boundary and exceeding the distance from the starting extreme, emit one
event. Holding the same displayed light preserves the leg. A change of axis, a multi-component
step or a reversal before the leg qualifies breaks the sequence.

A pixel contributes only when a solid block of the WCAG coarse size changes in its direction.
Pixels counted together must share the origins and threshold-crossing dates of successive qualifying legs. Opposite-phase
blocks can contribute on those dates. Each measured area lasts until its own first leg leaves the counting second. Apply the ordinary area threshold in the
same ten-degree window. Count the sampled comparisons independently. Report the larger
area-qualified count at each frame, and open a failure if either reading exceeds the limit.

This narrows [ADR 0252](0252-report-the-retained-wcag-red-trajectory-limits.md).

### Consequences

A library caller using fine-pattern admission can select a whole-frame area or a viewing
window. The former reports the full frame as the denominator and omits the window coordinates.
With a fast-flash merge interval, a same-direction return inside that interval restarts the
alternating sequence at its preceding opposite leg. The sampled counter still measures
merged runs. Omitting the red rule removes a red finding. Ofcom's optional nine-frame
reading applies to its own sampled detector. A custom rule set that combines that reading
with WCAG's synchronized red detector reports it as unevaluated on a synchronized red
finding under `leading-edge-spacing-on-synchronized-red`. Sampled flash findings, including
luminance, retain their exact pacing result under the original interpretation ID. Exact
evaluation for the synchronized finding would
need the intersection of each still-active group's original pixels with the close leading
edges across the whole second, including pairs before the group's first leg. No built-in
standard combines these two readings.

A measured rectangle of 288 pixels flashing together exceeds a quarter of an 850-pixel
window. Two 144-pixel patches flashing successively supply insufficient concurrent area.
Six transitions and a single fade still pass. The additional reading uses bounded state
per pixel and the existing integral-image window measurement.

Pixels reaching the threshold on different dates can form a genuine gradual flash with
insufficient evidence for this count. Curved trajectories and excursions beginning outside
the counting second also remain beyond the certificate. Sampled comparisons cover some
of these clips. [ADR 0282](0282-bound-wcag-area-for-sequential-bursts.md) bounds the sampled
area for successive small bursts. The synchronized count measures its own area.

### Confirmation

Run `cargo test -p seizurecheck-core --test flash -- red`. The full-field regression isolates
red from luminance. The spatial regression compares concurrent patches in both phases with
two successive bursts. The distance tests use adjacent blue codes either side of 0.2.
The existing reference digest checks the original fixtures.

## Pros and Cons of the Options

### Count synchronized single-channel excursions independently

This reading tests successive extrema of one component in a common group of pixels. Straight
paths give a verifiable endpoint test. Restricting the group loses sensitivity on complex scenes.

### Combine sampled and single-channel events at each pixel

Adding the two event streams before counting lets a sampled comparison spanning two intervening
turns turn six changes into seven. An early slow event also absorbs the first change of a later
genuine short burst in the same direction.

### Count each pixel's slow events on its own dates

Separate per-pixel counts admit two consecutive subthreshold patches whose seven dates never
coincide. A minimum same-direction area on each date misses coarse opposite-phase patches
and lets a succession of different helper patches supply the requisite area.

### Retain only sampled comparisons

A fixed lookback bounds storage and reproduces the sampled reference outcomes. It passes the
full-field red-to-magenta oscillation even when all seven opposing legs fit in one second.
