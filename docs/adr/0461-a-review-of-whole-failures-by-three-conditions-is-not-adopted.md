---
status: accepted
date: 2026-12-23
decision-makers: ["implementing coding agent; martinfrancois asked for the measurement and for no change of a verdict without his approval on 2026-12-23"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A review of whole failures by three conditions is not adopted

## Context and Problem Statement

Harmless motion can fail a rule set
([issue 37](https://github.com/martinfrancois/seizurecheck/issues/37)). Nine of the 24 harmless clips
fail at least one. Seven attempts were not adopted. The last two let scrolling credits
pass only where they also lost the laser grid of Tears of Steel under ITU-R or Trace.
[Issue 397](https://github.com/martinfrancois/seizurecheck/issues/397) asks for a method that loses no
flash.

[The eighth attempt](../research/motion-eighth-attempt.md) leaves the count alone and reviews each
luminance flash failure as a whole. It was measured in three forms, inside a prototype of seizurecheck
built on `0af6333f`. Does seizurecheck adopt one?

## Decision Drivers

* Passing content that flashes is the worse of the two mistakes
  ([ADR 0140](0140-motion-stays-in-the-flash-count.md)).
* Every flashing clip and scene that fails today keeps its failures, with the same times and rule
  sets.
* A method has to clear harmless clips that fail today, also ones it was not built on.
* What would rule a form out is written down before its run.

## Considered Options

* Keep every failure
* Clear a failure on the averaged picture and the motion
* Clear a failure on the averaged picture, the motion and the light along the motion

## Decision Outcome

Chosen option: "Keep every failure", because the form with two conditions passes two scenes that flash,
and the form with three clears none of the eight failing harmless clips of the reference set that were
run. The ninth, a 4K clip, was not run.

| Measured | Two conditions | Three conditions |
| --- | --- | --- |
| Acceptance scenes, Trace verdicts, other `flash` tests | unchanged | unchanged |
| Flashing files and the laser grid | every failure kept | every failure kept, because the form only adds a condition |
| Fine dots that pan and flicker by 26 or 67 cd/m2 | pass all six rule sets | keep every failure |
| Credits crawl of the reference set | passes | fails as today |
| The other harmless clips that were run | fail as today | fail as today |
| Nine failing cuts of films not used to build it | five pass | five pass |

That the credits crawl has to clear was written down before the form with three conditions ran. That
form lost no flash it was tested on, so for hazards alone it is a candidate. It is not adopted because it
does not clear the credits, because the hole in the second form was found only by a scene made for it
after every existing test had passed, and because the third form has met few such scenes. The forms were
changed after results were seen. martinfrancois can decide to take the third form further.

### Consequences

* Good, because seizurecheck passes nothing that it fails today.
* Good, because a later attempt has two new scenes that a method which follows motion has to keep
  failing.
* Bad, because issue 37 stays open. Scrolling credits and fast pans keep failing.
* Neutral, because no verdict, number, result digest or analysis version changes.

### Confirmation

* `cargo test -p seizurecheck-core --test flash motion_acceptance` holds the scenes a method has to keep
  failing. It does not hold the panning dots that flicker. A next attempt adds them first.
* [The research page](../research/motion-eighth-attempt.md) defines the forms and links the prototype.

## Pros and Cons of the Options

### Keep every failure

seizurecheck counts the transitions of each pixel, as today, and the report says how many of them
balance.

* Good, because every result stays.
* Bad, because nine of the 24 harmless clips fail at least one rule set.

### Clear a failure on the averaged picture and the motion

A failure goes when the picture averaged over 24 pixels of a 1,920-wide frame is within every limit, and
a motion that neither repeats nor returns explains at least 90% of the transitions in every frame.

* Good, because the credits crawl passes, and the laser grid keeps every failure.
* Bad, because the motion test allows 16 code values from frame to frame. Near white that is
  26 cd/m2, so moving detail that flickers passes.
* Bad, because the credits clip took 84 s instead of 1.7 s in the prototype.

### Clear a failure on the averaged picture, the motion and the light along the motion

As above, and the count whose state is carried along the motion has to be within every limit too.

* Good, because the moving detail that flickers keeps failing.
* Good, because five of nine failing cuts from other films pass, one of them a pan.
* Bad, because the credits crawl fails again. At 3.75 pixels a frame its strokes shimmer on the pixel
  grid, over 31.8% of a WCAG field.
* Bad, because two flashes that are each seen by another condition were kept by only about 2 points.
* Bad, because it costs more than the form with two conditions.

## More Information

Look at this again when a source or measured verdicts of an established analyser say which side fine
scrolling text and the flicker scenes are on, or when the light between pixels can be read without the
shimmer. The page lists what was not measured.
