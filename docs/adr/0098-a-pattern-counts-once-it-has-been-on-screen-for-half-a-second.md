---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A pattern counts once it has been on screen for half a second

Narrowed by [ADR 0292](0292-turns-and-returns-do-not-count-where-the-stripes-are-shown-unchanged.md): a pixel that returns
does not count in a tile whose stripes the sums of grey code values show unchanged.

## Context and Problem Statement

ISO 9241-391 (2014 draft), 5.3.1, restricts a regular pattern only when it lasts 0.5 s or
longer. Ofcom Annex 1, ITU-R BT.1702-3 and NHK/JBA state no duration. Read without one, a single
frame of a striped shirt in a fast cut would fail them. Other sources:

- Wilkins, Emmett and Harding (2005): a response to a pattern in under 0.5 s is rare, and the
  usual latency is 1 to 2 s.
- The consensus paper of Harding and others (2005) proposes a limit for a pattern "presented for
  ≥0.5 s".
- The Harding FPA manual says that under Ofcom a pattern may "persist for up to half a second".
- EA IRIS fails a pattern after 0.5 s.

How long must a pattern be on screen before it counts, under each rule set, and how is that time
measured?

## Decision Drivers

* A text's own number decides
  ([ADR 0017](0017-each-rule-set-keeps-its-own-boundaries.md)).
* The order of sources in the
  [four-step procedure](0015-four-step-procedure-for-interpretations.md).
* Time is exact: rational frame timestamps, no rounding
  ([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md)).
* A pattern that blinks must not escape by being absent for a frame.

## Considered Options

* No minimum under Ofcom, ITU-R and NHK/JBA; 0.5 s under ISO
* 0.5 s or longer under all four rule sets
* Longer than 0.5 s under Ofcom, ITU-R and NHK/JBA; 0.5 s or longer under ISO

## Decision Outcome

Chosen option: "0.5 s or longer under all four rule sets", because ISO states the number and
step 1a of the procedure fills the other three texts from it.

- A pixel is on screen as part of a pattern from the timestamp of the first frame that shows it
  there to the end of the current frame. A frame ends when the next one begins. The last frame
  of a video ends after the duration the container gives it, or after the time between the last
  two frames when the container gives none.
- The pixel counts when that time is 0.5 s or more: `2 * (end - first) >= 1 s`, on rational
  timestamps. At 30 frames per second that is the 15th frame in a row.
- An absence shorter than 0.5 s does not end the time on screen. The pixel keeps its first
  timestamp, and the reappearance is a flash of the pattern
  ([ADR 0100](0100-pattern-motion-classes-from-polarity-flips.md)). After an absence of 0.5 s or
  more the time starts again.
- The time is kept per pixel, so a pattern that moves across the frame counts where it has
  stayed.

The boundary is ISO's, 0.5 s or longer, for all four. The Harding FPA manual's wording would
pass a pattern of exactly 0.5 s. It is a tool maker's text (step 1c) and comes after a
standard's (step 1a).

What is left (step 4): under Ofcom, ITU-R and NHK/JBA a pattern over an area limit that is gone
before 0.5 s passes, and the result carries a warning that says so. Under ISO no warning is
needed, because its text has the limit.

### Consequences

* Good, because one cut to a striped picture can't fail a video.
* Good, because the four rule sets share one time test.
* Good, because a pattern shown in short bursts still counts, as a changing pattern.
* Bad, because Ofcom, ITU-R and NHK/JBA verdicts rest on a number their texts do not state. The
  result names the interpretation, and the warning shows the cases it decided.
* Bad, because the per-pixel time costs two frame numbers per pixel and detector.
* Neutral, because a pattern that flashes on for single frames more than three times a second
  also fails the flash rule, which has no minimum time.

### Confirmation

Tests the implementation generates, from the
[pattern model](../architecture/pattern-model.md#tests-seizurecheck-must-generate): a pattern over
50% of the frame shown for 14 frames at 30 frames per second passes and for 15 frames fails,
under each of the four rule sets, and the same at 25 and 60 frames per second with 12 and 13,
and 29 and 30 frames.

## Pros and Cons of the Options

### No minimum under Ofcom, ITU-R and NHK/JBA; 0.5 s under ISO

One frame with a pattern over the area limit would fail the three broadcast rule sets.

* Good, because it adds nothing to those texts.
* Bad, because single frames of fences, blinds and striped clothes at a cut would fail ordinary
  footage, which no published tool does.
* Bad, because the science behind the rules finds no response to a pattern that short.

### 0.5 s or longer under all four rule sets

Every rule set counts a pattern from the frame at which it has been on screen for 0.5 s.

* Good, because the number is a standard's, and the consensus paper, Wilkins 2005, Harding FPA
  and IRIS all use half a second.
* Bad, because three texts do not state it.

### Longer than 0.5 s under Ofcom, ITU-R and NHK/JBA; 0.5 s or longer under ISO

The three broadcast rule sets would follow the Harding FPA manual and pass a pattern of exactly
0.5 s.

* Good, because it matches the tool most broadcasters use.
* Bad, because it ranks a tool maker's wording above a standard's, against the procedure.
* Bad, because it is the more lenient boundary.

## More Information

The prototype's results for 14 and 15 frames are in the
[pattern prototype](../research/pattern-prototype.md).

martinfrancois was not asked about this decision and was not told before it was made. It is on
the list for his review in the pull request that added this record.
