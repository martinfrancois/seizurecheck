---
status: accepted
date: 2026-11-20
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers]
---

# Bound WCAG flash area for two successive bursts

## Context and Problem Statement

At 120 fps, two adjacent 12 by 12 patches each make seven qualifying changes. The first finishes
56 still frames before the second starts. WCAG analysis version 13 reports a red-flash failure
covering 288 of 850 field pixels when the second patch finishes. During each burst only 144
pixels change. When should the per-pixel count exclude a failure for this reason?
[Issue 293 and standalone reproduction](https://github.com/martinfrancois/seizurecheck/issues/293)

## Decision Drivers

* WCAG 2.2 SC 2.3.1 limits the area of concurrent flashes in each field. Its Understanding page
  describes measuring the area flashing at the same time. Neither gives a tolerance for two
  regions changing on different frames. [Threshold definition](https://www.w3.org/TR/2024/REC-WCAG22-20241212/#dfn-general-flash-and-red-flash-thresholds)
  and [Understanding 2.3.1](https://www.w3.org/WAI/WCAG22/Understanding/three-flashes-or-below-threshold.html#intent).
* The 52 WCAG reference cases use individual masks. The 20 broadcast interference cases in
  ADR 0045 exercise other standards. The existing alternate-frame test has overlapping bursts.

## Considered Options

* Apply the two-interval area bound
* Add all pixels with enough recent runs
* Require a large simultaneous transition

## Decision Outcome

Chosen option: "Apply the two-interval area bound", because the changed pictures establish an
upper bound even for regions flashing out of phase. Include the counting second and every source picture that could begin a sampled change
counted there. Split that interval in two. In each, take the bounding rectangle of all RGB changes anywhere
in the picture. If both rectangles fit the area limit, the flash kind being measured cannot
exceed it in that field.

Step 1 of [ADR 0015](0015-four-step-procedure-for-interpretations.md) decides that the area
must flash concurrently. The rectangle check is seizurecheck’s sufficient test. The source
gives neither a synchrony tolerance nor a method for separating bursts.

A sampled transition can need an earlier picture. Include motion back to the earliest
first-changed picture its lookback admits. Only admitted transitions of the measured kind determine its source interval. For WCAG luminance, a transition measured from an
extreme other than the immediately preceding luminance has unbounded support. Keep the
per-pixel area reading throughout any second that counts such a transition.

For the proof, credit each pixel with activity throughout the span from its first relevant
change to its last. A span reaching a time in the first interval must have a change in the first
interval. A span reaching the later interval must have a change in that interval. Each rectangle therefore
contains every such active pixel at that time, including pixels between changes. Intersecting it
with any placement of the field can only reduce its area. If the two rectangles do not fit,
use the existing count and densest-window calculation. ADR 0280 independently measures a
synchronized red cohort. Its area and count enter the report after this sampled-area check.

### Consequences

* Good, because sequential coarse patches pass and concurrent patches above the limit still fail,
  including patches whose changes alternate between pictures.
* Bad, because unrelated motion, a sparse footprint with a large bounding box, or three distinct
  bursts can defeat the proof. A reported failure in those cases still relies on ADR 0045.
* The check reads adjacent RGB planes. It retains at most one rectangle per changed picture and kind in
  its source interval. The two kinds share the RGB scan.

### Confirmation

Run the flash integration test `wcag_distinguishes_sequential_patch_bursts_from_overlapping_bursts`
and the core unit test `every_certified_window_bounds_the_overlap_of_pixel_activity`. The latter
compares every four-frame sequence of three-pixel change masks with an exhaustive split and
checks each accepted window against the overlap of the per-pixel spans.

## Pros and Cons of the Options

### Apply the two-interval area bound

A rectangle encloses all RGB changes in an interval. Use the longest fitting prefix of the
source interval. Any earlier split gives a larger suffix, so a suffix that fails this test
rules out every earlier split.

* Good, because the proof does not depend on a direction, a flash-duration interpretation, or an
  arbitrary synchrony tolerance. Only history before the earliest required source picture can be discarded.
* Bad, because small nonsynchronous areas with complex geometry can still add up.

### Add all pixels with enough recent runs

ADR 0045 counts pixels independently, then finds the most active viewing field.

* Good, because overlapping, out-of-step flashes retain their area.
* Bad, because a stationary patch still contributes its prior runs after a disjoint burst begins.

### Require a large simultaneous transition

Admit a counted frame only when enough pixels cross a threshold in that frame.

* Good, because the sequential fixture passes.
* Bad, because two patches toggling on alternate frames each complete seven changes during the
  same overlapping burst. Every individual frame falls below the area limit.

## More Information

The single-patch and spaced inputs in issue 293 both pass. The simultaneous input fails at
7/120 s for 288 of 850 pixels. On the spaced input, changing the blue code of one corner pixel
from 0 to 1 during frame 3 restores the legacy failure. Three adjacent 9 by 12 patches that
change seven times each starting at frames 1, 33 and 64 also fail for 324 pixels. A direct sweep
of the first-to-last movement span of each pixel gives peak areas of 145 and 108 pixels on those
two inputs. The rectangle bound leaves these cases open.

The split belongs to the interval supporting this count. For example, let one pixel change in each of four
pictures, in order at columns 0, 1, 2 and 0, with a two-pixel limit. The full sequence needs
three successive rectangles. After the first picture leaves the second, columns 1 and 2 fit
together and column 0 fits alone. Retaining a split chosen before the window would miss this.

The published WCAG expectations agree on 48 of 52 cases. All four existing disagreements and
the outcomes of the broadcast interference cases are recorded in the
[Trace reference results](../reference-set/trace-disagreements.md).
