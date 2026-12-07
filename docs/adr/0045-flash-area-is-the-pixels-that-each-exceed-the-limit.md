---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Flash area is the set of pixels that each exceed the transition limit

Narrowed by [ADR 0282](0282-bound-wcag-area-for-sequential-bursts.md) for successive small WCAG flashes.

## Context and Problem Statement

ITU-R BT.1702-3 and Ofcom forbid a sequence of flashes when "the combined area of flashes occurring
concurrently" is larger than a quarter of the screen. ISO 9241-391 5.2.1 and NHK/JBA rule 1 (2) set
the same limit in their own words, and WCAG sets it for a 10 degree field. None says what
"concurrently" means when several areas flash at different moments, or whether the count belongs to
the screen, to an area or to a pixel. How does seizurecheck turn per-pixel transitions into an area?

## Decision Drivers

* Trace's two interference sets were built to test exactly this for ITU-R, Ofcom and ISO.
* Harding FPA, the tool broadcasters accept, publishes how it measures.
* The area must be an exact pixel count.
* A standard's text decides its boundary.

## Considered Options

* Count frame-wide events: a transition counts when enough of the frame makes it at once
* Count per pixel, and admit a transition only when enough of the frame makes it at once
* Count per pixel, then measure the area of the pixels that exceed the limit

## Decision Outcome

Chosen option: "Count per pixel, then measure the area of the pixels that exceed the limit",
because it is what Harding FPA publishes and the only option that gives every listed result of
Trace's interference sets.

At each frame the flash area is the set of pixels with more than 6 runs in the last second. ITU-R,
Ofcom, ISO and NHK/JBA fail when it covers more than 25% of the frame. WCAG fails when more than
25% of any window of its 10 degree field lies in it. Exactly 25% passes under all five: each text
puts its limit above a quarter.

Deciding steps of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): step
1b (Trace's interference sets) and step 1c (Harding FPA's published description).

### Consequences

* Good, because two areas that flash out of step add up when each pixel saw more than six
  transitions, which is the stricter reading of "concurrently".
* Good, because the measured value in a report is a pixel count a reader can check on a still.
* Bad, because every pixel carries its own run history.
* Bad, because per-pixel counting is sensitive to camera motion: a moving edge makes transitions
  at the pixels it crosses. Motion handling is an open point for measurement on real footage.

### Confirmation

`broadcast_30fps_inf01` must agree in all 10 videos and `broadcast_30fps_inf02` in all 10 once the
background of four of its definitions is corrected. Tests must hold an area of exactly 25%, one
pixel less and one pixel more.

## Pros and Cons of the Options

### Count frame-wide events: a transition counts when enough of the frame makes it at once

The count belongs to the frame. Any area above a quarter that transitions adds one.

* Good, because it needs no per-pixel history.
* Bad, because `broadcast_30fps_inf01/f002c015_f001cs012` has two areas that together make more
  than six large transitions while no pixel sees more than six. Trace expects a pass. This option
  agrees with 133 of 138.

### Count per pixel, and admit a transition only when enough of the frame makes it at once

Each pixel counts its own transitions, but only those that more than a quarter of the frame makes
in the same direction at the same time. A pixel with more than six fails the video.

* Good, because it reads "concurrently" as "at the same instant".
* Bad, because `broadcast_30fps_inf02/f002tc03_f004ics03` has a small overlap of two large areas
  whose pixels see more than six transitions. Trace expects a pass. This option agrees with 134 of
  138.

### Count per pixel, then measure the area of the pixels that exceed the limit

Each pixel counts all of its transitions. The area is measured over the pixels above the limit.

* Good, because it agrees with 137 of 138, and the one disagreement is a wrong background colour
  in a definition.
* Good, because Harding FPA describes its diagnostic as the number of transitions seen by the most
  active quarter of the picture over the most recent second.
* Neutral, because the Trace 2024 proposal uses a different model, recorded in
  [ADR 0046](0046-trace-2024-admits-transitions-through-a-synchrony-gate.md).

## More Information

Harding FPA's page on how to interpret its results says its count rises when "at least 25%" of
the pixels have seen an extra transition. The standards say "more than". The text decides, see [ADR
0008](0008-standards-text-decides-over-harding.md) and [ADR
0017](0017-each-rule-set-keeps-its-own-boundaries.md). No Trace video has an area of exactly 25%:
the nearest are 24.81% and 25.19% of the frame. WCAG's wording "contiguous" is not read as a
connectivity test, because Trace's WCAG area sets expect failures for hollow, split and diffuse
shapes.
