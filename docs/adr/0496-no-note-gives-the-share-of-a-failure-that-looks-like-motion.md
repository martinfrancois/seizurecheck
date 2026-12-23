---
status: accepted
date: 2026-12-23
decision-makers: ["coordinating coding agent", "implementing coding agent"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# No note gives the share of a failure that looks like motion

## Context and Problem Statement

Harmless motion can fail a rule set, and the reader has to judge such a failure from the stills of
the HTML report. [Issue 396](https://github.com/martinfrancois/seizurecheck/issues/396) asks for a
note under the failure that says what share of it looks like motion, without changing the verdict.
The note has to be on the harmless clips that fail through motion, and on no flash of the reference
set unless it says that it can't tell. Can a measured share do that?

## Decision Drivers

* A reader who sees "looks like motion" under a real flash may ignore a hazard.
* The laser grid of Tears of Steel is part of the reference set, and issue 396 names it.
* A failure already says how many of its transitions balance and that it may be a false alarm if
  motion alone made them ([ADR
  0289](0289-the-motion-note-says-that-a-failure-from-motion-alone-may-be-a-false-alarm.md)).

## Considered Options

* Keep the note on balanced transitions
* Add the share that motion explains
* Add a note for fine detail in steady motion only

## Decision Outcome

Chosen option: "Keep the note on balanced transitions", because motion explains 90% of the laser
grid and 88% of a harmless street pan under ITU-R, so no limit on a share puts the note on the pan
and keeps it off the grid. The note that issue 396 asks for is not built.

### Consequences

* Good, because no report plays down a flash.
* Bad, because the reader still judges a failure from motion by its stills.
* Neutral, because no output changes.

### Confirmation

[The research
page](../research/motion-ninth-attempt.md#can-a-note-say-that-a-failure-looks-like-motion) holds the
shares of each clip and names the prototype that measured them.

## Pros and Cons of the Options

### Keep the note on balanced transitions

The summary, the JSON and the HTML report say what share of the transitions balance, as today.

* Good, because it claims nothing about what made the failure.
* Bad, because motion and small lights lit in turn balance alike.

### Add the share that motion explains

Each failure names the share of its transitions that a motion explains, where the picture neither
repeats nor returns.

* Good, because repeating motion is told apart: lights lit in turn read 0%.
* Good, because lightning and the main failure of a stroboscope read 14% or less.
* Bad, because the laser grid reads 90%, more than the street pan.
* Bad, because a harmless car park and a harmless dog cart read 45% and 25%.
* Bad, because fine dots that flicker during a pan read 100%.

### Add a note for fine detail in steady motion only

The note appears when the averaged picture is within every limit and motion explains at least 90% in
every frame. It was measured on up to 16 frames of each failure.

* Good, because in the reference set it is on no flash that was measured.
* Bad, because of the nine harmless clips that fail, it is on the credits crawl and on one of two
  failures of the sea waves only. The [eighth attempt](../research/motion-eighth-attempt.md), which
  read every frame, kept the sea waves by its motion condition.
* Bad, because it is also on fine dots that flicker during a pan, so it has to say that it can't
  tell the two apart.
* Bad, because the measurement took the credits clip from 33 s to 229 s in an untuned prototype on a
  shared machine.

## More Information

Issue 396 waits with [issue 397](https://github.com/martinfrancois/seizurecheck/issues/397) as
research. Look at this again when harmless motion can pass by a method of its own, which makes the
note unnecessary, or when a signal is found that reads the laser grid lower than the street pan.
