---
status: accepted
date: 2026-12-23
decision-makers: ["coordinating coding agent", "implementing coding agent"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Fine balanced changes stay in the count along the motion

## Context and Problem Statement

[ADR 0461](0461-a-review-of-whole-failures-by-three-conditions-is-not-adopted.md) did not adopt a
review that clears a whole failure. Its strictest form lost no flash it was tested on, and kept the
harmless credits crawl. Thin strokes that move 3.75 pixels a frame shimmer on the pixel grid, and
the count along the motion reads that as flashing.

The [ninth attempt](../research/motion-ninth-attempt.md) leaves out changes along the motion that
are finer than WCAG's 0.1 degree and that balance inside 0.2 degree. It also found that the maker of
the Harding FPA published in 2004 that motion of up to 1/8 of the screen per frame is compensated
before flashes are counted ([explanatory notes, section
3.1.1](https://web.archive.org/web/20050512043123/http://hardingfpa.co.uk:80/documents/explanatory_notes.pdf)).
Does either let harmless motion pass now?

## Decision Drivers

* Passing content that flashes is the worse of the two mistakes ([ADR
  0140](0140-motion-stays-in-the-flash-count.md)).
* What rules a form out is written down before its run, and no value is changed after it.
* A tool maker's published reading fills a gap where the texts and Trace's test videos are silent
  ([ADR 0015](0015-four-step-procedure-for-interpretations.md), step 1).

## Considered Options

* Keep every failure
* Leave fine balanced changes out of the count along the motion
* Compensate motion up to 1/8 of the screen, as the maker of the Harding FPA defines it

## Decision Outcome

Chosen option: "Keep every failure", because leaving out fine balanced changes still keeps the
credits crawl, with 25.5% of a WCAG field against a limit of 25%, and because the maker's definition
would pass flashing. The definition is recorded and not adopted.

Step 1c of [ADR 0015](0015-four-step-procedure-for-interpretations.md), a tool maker's published
reading, does not carry the definition, for three reasons:

* The step fills a gap in a text. What counts as a flash is no gap: the rules count opposing changes
  of luminance, and none exempts a change because motion made it. ITU-R BT.1702-3 Annex 3 names a
  motion step in an example framework, without a method or a limit. [ADR
  0140](0140-motion-stays-in-the-flash-count.md) says that by this annex motion must not count and
  that no method is given, and it measured candidates to fill that gap. This record reads the annex
  more narrowly. The stated purpose of its motion step is fewer spurious detections, so the annex
  doesn't say that a flash which a motion could also explain is no flash. Lights lit in turn show
  why that matters: the change of light is real, whatever else could give the same frames.
  Where a text and the maker's reading differ, the text decides ([ADR
  0008](0008-standards-text-decides-over-harding.md)).
* An implementation close to it loses five of the 12 motion acceptance tests, among them lights lit
  in turn.
* It describes the analyser of 2004 and gives no source for the exemption. No current document found
  repeats the limit.

### Consequences

* Good, because seizurecheck passes nothing that it fails today.
* Good, because a published limit for motion compensation is now known, which [ADR
  0178](0178-one-shift-for-the-whole-picture-is-not-adopted-either.md) asked for.
* Bad, because scrolling credits and fast pans keep failing. [Issue
  397](https://github.com/martinfrancois/seizurecheck/issues/397) stays open as research.
* Neutral, because no verdict, number, result digest or analysis version changes.

### Confirmation

* `cargo test -p seizurecheck-core --test flash motion_acceptance` holds the scenes that a method
  has to keep failing. The maker's definition would lose five of the 12.
* [The research page](../research/motion-ninth-attempt.md) defines the form and links the prototype.

## Pros and Cons of the Options

### Keep every failure

seizurecheck counts the transitions of each pixel, as today, and motion counts as flashing.

* Good, because every result stays.
* Bad, because nine of the 24 harmless clips fail at least one rule set.

### Leave fine balanced changes out of the count along the motion

The strictest form of ADR 0461, where a change along the motion counts only if it covers a block of
0.1 degree or does not balance.

* Good, because the shimmer of the credits falls from 31.8% to 25.5% of a WCAG field.
* Good, because every flicker scene it ran on keeps failing.
* Bad, because the credits stay over the limit in 4 of 193 frames.
* Bad, because dots that swap brightness during a pan read 30.4%, so little room is left between a
  harmless crawl and a flicker.

### Compensate motion up to 1/8 of the screen, as the maker of the Harding FPA defines it

The picture is moved back along its motion before the transitions are counted. The [fifth
attempt](https://github.com/martinfrancois/seizurecheck/issues/37#issuecomment-7482114777) did
nearly this, without the limit.

* Good, because it is a published definition from the maker of the analyser that broadcasters
  accept.
* Good, because the fifth attempt passed every motion false alarm in the footage it was run on under
  ITU-R.
* Bad, because it does not pass every pan: generated stripes with a period of 32 pixels that pan by
  8 pixels a frame stay at 75.2% of the frame or more.
* Bad, because it lost 10 of 37 generated flashing scenes.
* Bad, because it lost five of the 12 acceptance tests: lights in three groups lit in
  turn, lights in two groups that drift, a texture that jumps to the side and back, lights between
  the rows of a moving texture, and lights beside a pan. Their shifts are far below 1/8 of the
  screen, so the limit brings none of them back.
* Bad, because no study found tested lights lit in turn in three or more groups, so nothing shows
  that they are harmless.
* Bad, because the notes are from 2004 and give no source for the exemption. Whether the current
  analyser still works that way is not published.
* Bad, because motion explains most of the laser grid of Tears of Steel too.

## More Information

Look at this again when verdicts of a current Harding FPA are known on the credits crawl, the street
pan, the laser grid, lights in three groups and the flicker scenes of the research page. Until then
issue 397 stays open.
