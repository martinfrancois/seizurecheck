---
status: accepted
date: 2026-12-20
decision-makers: [martinfrancois, implementing coding agent]
consulted: []
informed: [Future maintainers]
---

# Count a displayed pulse during a pan

## Context and Problem Statement

In [issue 299](https://github.com/martinfrancois/seizurecheck/issues/299), a regular pattern
covers 588 of 1920 columns. Its light stripes go from code 255 to 195 and back in ten frames.
At 15 frames per second the four pattern checks fail when the stripes move two pixels per
frame and pass when they move three. [ADR 0239](0239-follow-pulsing-stripes-two-samples.md)
stops following the stripe after a shift of two samples.

The example also has another explanation. A pan of 603 pixels per frame over a strip painted
at fixed levels can produce the same pictures. With a 588-column opening, every visible stripe
can be new in every frame. Even a pan that leaves part of the previous picture visible can
produce a pulse across most of a regular pattern.

ISO 9241-391:2016 clause 5.3 b) and note 1, ITU-R BT.1702-3 Attachment 1 to Annex 1 and
Ofcom Annex 1 paragraphs 5 and 5.1 distinguish a changing pattern from smooth flow. The
NHK/JBA rule set uses the ITU-R pattern limits for rule 3. Which test applies when a pan
displays a pulse?

## Decision Drivers

* The same displayed pictures must give the same verdict.
* A single apparent match during a pan can link different light stripes.
* Test the pattern's time on screen separately from the time between critical steps.

## Considered Options

* Follow a displayed pulse with agreement from neighbouring stripes
* Require proof that the same material stayed visible
* Follow the nearest matching stripe alone

## Decision Outcome

Chosen option: "Follow a displayed pulse with agreement from neighbouring stripes", because
the pulse is visible across the patch even when each panel coming into view has fixed levels.
In [the agreed reading](https://github.com/martinfrancois/seizurecheck/issues/299),
martinfrancois chose to count that pulse. The matching test is an implementation choice.
The standards give no displacement or overlap threshold for it.

Keep the existing local and two-sample matches. If neither matches, read the previous stripe
at the midpoint of the current one. Equal widths and more than half the stripe in common
give one possible displacement. Require a shift below half the period, and check both edge
distances, scan direction and polarity at the corresponding sample in the previous picture.

In the current picture, require the sample's luminance to agree with both ends of its stripe.
Look two stripe widths either way along the scan line. Require a sample of the same luminance,
polarity, scan direction and distances to both ends at each place. These checks cost the
same number of lookups whatever the width of the stripe. The tracked level is still the mean
of the interior samples.

Only the samples with a match carry their histories. The existing tile vote and connected
pattern area decide how much of the picture counts. A qualifying step and return must still
lie within the same half-second window. The time the regular pattern must remain on screen
is a separate test under ISO 9241-391:2016 clause 5.3 d) and
[ADR 0098](0098-a-pattern-counts-once-it-has-been-on-screen-for-half-a-second.md).

### Consequences

* Good, because a visible pulse takes precedence over smooth flow, including when part
  of the picture stays fixed beside a pan.
* Bad, because two stripe widths away is one pair away only where a stripe is as wide as its gap. Other
  stripes lose the pulse above two samples, and so can equal ones after lossy encoding
  ([issue 1077](https://github.com/martinfrancois/seizurecheck/issues/1077)).
* Bad, because unequal widths, noise or clipping can break a match. Agreement at the
  sampled positions cannot establish that every sample of a stripe has the same luminance.

### Confirmation

Run `cargo test --locked -p seizurecheck-core --test pattern pulse::` and
`cargo test --locked -p seizurecheck-core --lib issue_299`. The tests check the failure kind
at 15 and 30 frames per second, both directions at the overlap boundary, the two-sample
case, soft edges, and a pulse confined to half the patch.

## Pros and Cons of the Options

### Follow a displayed pulse with agreement from neighbouring stripes

Use the match above to carry the pulse history between pictures.

* Good, because the test catches the pan over 1400-column panels at 1403 pixels per frame,
  with or without a fixed column. Each step leaves 517 columns of the previous picture
  visible except for any part hidden by the fixed column.
* Bad, because the test can miss a pulse near the edge of a patch where a neighbour is absent.

### Require proof that the same material stayed visible

Exclude any pulse that a translation of a steady pattern could explain.

* Good, because a steady painted strip never counts as pulsing under this reading.
* Bad, because the 603-pixel pan and the three-pixel pulse have identical pictures.

### Follow the nearest matching stripe alone

Use the positions of both edges to infer a shift without checking neighbouring stripes.

* Good, because a stripe can still match when its neighbours pulse out of phase.
* Bad, because a pan of 23 pixels per frame over period-20 stripes of different steady levels
  gives an apparent three-pixel shift and a pulse on one path. Nearby stripes show different
  parts of the cycle.

## More Information

martinfrancois decided on 2026-12-27 that
[issue 1077](https://github.com/martinfrancois/seizurecheck/issues/1077) is left for a version after 1.0.0.
