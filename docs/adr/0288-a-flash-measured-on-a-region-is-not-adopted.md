---
status: accepted
date: 2026-11-29
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A flash measured on a region is not adopted

## Context and Problem Statement

seizurecheck counts the transitions of each pixel. An edge that moves gives the pixels it crosses the
same transitions as a flash, so the credits crawl and the street pan of Tears of Steel fail ITU-R,
Ofcom and ISO (provisional), and nine of the 24 harmless clips fail at least one rule set
([issue 37](https://github.com/martinfrancois/seizurecheck/issues/37)). Three readings were measured
and not adopted, a balance test in boxes and two that look for the shift of the picture
([ADR 0140](0140-motion-stays-in-the-flash-count.md),
[ADR 0156](0156-a-shift-test-with-a-return-test-is-not-adopted-either.md),
[ADR 0178](0178-one-shift-for-the-whole-picture-is-not-adopted-either.md)). The same count has
the opposite gap: a flashing patch that moves passes, because no pixel sees enough of its flashes
([issue 300](https://github.com/martinfrancois/seizurecheck/issues/300)).

One idea answers both without looking for a shift: measure a flash on the luminance of a region.
The mean of a region several text lines tall barely changes while text scrolls through it, and it
keeps changing while a flashing patch moves through it. The first prototype tried a box mean at
four sizes and dropped it for two reasons that a better form might avoid
([motion prototype](../research/motion-prototype.md)).
[The fourth attempt](../research/motion-fourth-attempt.md) measured the idea in four forms
against the acceptance scenes of
[issue 67](https://github.com/martinfrancois/seizurecheck/issues/67) and the moving patch of issue
300. Does seizurecheck adopt one?

## Decision Drivers

* Passing content that flashes is the worse of the two mistakes (ADR 0140).
* Every acceptance test of issue 67, every pinned flash test and the generated tests at the area
  limit keep their results.
* A number in a reading needs a source or a measurement that fixes it
  ([ADR 0015](0015-four-step-procedure-for-interpretations.md)).
* A prediction is written before a measurement, and the smallest test that can refute a reading
  runs before any build inside seizurecheck.

## Considered Options

* Keep the count per pixel
* The region in place of the pixel
* The region as a gate on the pixel's transitions
* The region added to the pixel's count

## Decision Outcome

Chosen option: "Keep the count per pixel", because every other option passes a scene that the
acceptance tests fail or fails a scene that seizurecheck passes under the broadcast rule sets on the
authority of Trace's lists, at every region size that does what the option is for.

All areas are the largest ITU-R flash area as a share of the frame, measured on a copy of the
count outside seizurecheck that agrees with seizurecheck at `7e181e9b` to 0.02 points on both clips.
Region sizes are pixels of a 1920 by 1080 frame.

| Reading | Size | Credits crawl | Street pan | Lights of 4 pixels in two groups, lit in turn | Rectangle of 24.81% of the frame |
| --- | --- | --- | --- | --- | --- |
| Per pixel, as today | | 37.2% | 35.9% | 50.0% | 24.8% |
| Region in place of the pixel, sliding box | 24 | 0.9% | 17.1% | 1.6% | 26.4% |
| Region in place of the pixel, fixed cells | 24 | 0.7% | 16.9% | 0.0% | 25.8% |
| Region as a gate | 12 | 22.5% | 22.2% | 0.1% | 24.8% |
| Region as a gate | 16 | 7.6% | 18.1% | 0.8% | 24.8% |

* The credits pass from a size of 24 where the region replaces the pixel and from 12 where it is
  a gate. Lights of 4 pixels pass at a size of 8 and at every size from 16 in every form, and at
  12 as well where the region is a gate. No size passes the credits and fails these lights.
* Where the region replaces the pixel, the edge of every flashing area moves. The rectangle of
  24.81% fails from a size of 4.
* The region added to the count fails the moving patch of issue 300 from a region of 150 of the
  frame's 1,000 columns (27.3%). Four areas of 250 columns side by side that are lit in turn fail
  from 125 (30.0%). No pixel of them has two flashes in a second, and seizurecheck passes them under
  ITU-R, Ofcom and ISO (provisional)
  ([ADR 0045](0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md)). A flashing patch
  that moves is, frame for frame, a row of overlapping areas lit in turn.
* The added region grows a flash that stands still, from 30.0% of the frame to 36.1% at a region
  of 150 columns.
* No rule text names a region over which light is summed. ITU-R BT.1702-3, the Ofcom guidance and
  WCAG 2.3.1 give a share of the screen or a window.

Deciding step of the four-step procedure: step 1 gives no region size. Step 2 measured the
readings. Step 3 asks for the strictest value that gets every video of the reference set right,
and no size gets the harmless clips and the acceptance scenes right at once. Step 4 stays as
[ADR 0158](0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md) left it,
with the words of
[ADR 0289](0289-the-motion-note-says-that-a-failure-from-motion-alone-may-be-a-false-alarm.md).

### Consequences

* Good, because seizurecheck passes nothing it fails today, and no number without a source enters the
  analysis.
* Good, because a later attempt knows that summing light over a region meets the same pair as
  following the motion: lights in groups lit in turn and a periodic picture that moves give the
  same frames (ADR 0178).
* Bad, because issue 37 stays open with the same counts, and issue 300 stays open. Credits and
  fast pans keep failing the broadcast rule sets, and a flashing patch that moves keeps passing.
* Neutral, because no verdict, number, result digest or analysis version changes.

### Confirmation

* `cargo test -p seizurecheck-core --test flash motion_acceptance` holds the scenes a reading has to
  keep failing, among them lights of 4 and 8 pixels.
* `cargo test -p seizurecheck-core --test flash moving_flashes` holds the moving patch, which
  passed when this was measured and fails since
  [ADR 0465](0465-a-flash-that-moves-is-counted-over-the-whole-frame.md).
* `cargo test -p seizurecheck-core --test flash transitions_of_different_pixels_do_not_add_up_to_a_count`
  holds areas that flash one after the other as a pass.
* [The research page](../research/motion-fourth-attempt.md) defines each form so that it can be
  measured again.

## Pros and Cons of the Options

### Keep the count per pixel

seizurecheck counts the transitions of each pixel, as today, and a failure whose transitions balance
says so in the report.

* Good, because every pinned result stays.
* Bad, because two of the 24 harmless clips fail the broadcast rule sets and nine fail at least
  one rule set.
* Bad, because a flash that moves its own width in ten frames passes.

### The region in place of the pixel

The mean luminance of a box around the pixel, or of a fixed cell of the frame, takes the place of
the pixel's luminance in the count.

* Good, because at a size of 24 the credits fall to 0.9% and the street pan to 17.1%.
* Bad, because lights of 4 pixels lit in turn pass at a size of 8 and from 16 on, and lights of 8
  pixels at 16 and from 32 on.
* Bad, because the area of every flash grows with the region, and a rectangle of 24.81% of the
  frame fails from a size of 4.

### The region as a gate on the pixel's transitions

A pixel is counted as today, and its transition counts only when the mean of the box around it
has a transition in the same direction at the same frame.

* Good, because the edge of a flashing area stays, and both rectangles keep their sides of the
  limit at every size.
* Good, because at a size of 12 it fails lights of 8 pixels, lights in three groups and new noise
  while both harmless clips pass.
* Bad, because lights of 4 pixels pass from a size of 8, and at 16 lights of 8 pixels pass.
* Bad, because the two clips pass by 2.5 and 2.8 points at the one size that keeps the most, and
  the hologram of Tears of Steel falls from 41.1% to 31.0% there and to 25.7% at 128.

### The region added to the pixel's count

Today's count stays. A second count runs on the mean of a region around each pixel, and a pixel
whose region is over the limit joins the flash area.

* Good, because no failure of today turns into a pass, and the moving patch fails from a region
  of 150 columns.
* Good, because its region part finds nothing on 22 of 23 harmless clips.
* Bad, because three and four areas lit in turn fail, which ADR 0045 passes.
* Bad, because a flash that stands still grows, so a flash just under the area limit fails.
* Bad, because the region width has no source.

## More Information

[The research page](../research/motion-fourth-attempt.md) holds every table, the predictions and
what was not run. Look at this decision again when a text or a published measurement says whether
lights lit in turn in small groups are a hazard, or when verdicts of Harding FPA on the acceptance
tests and the harmless clips are measured, as ADR 0178 asked.
