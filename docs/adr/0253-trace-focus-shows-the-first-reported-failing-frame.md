---
status: accepted
date: 2026-11-18
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois]
---

# Trace focus shows the first reported failing frame

## Context and Problem Statement

[Issue 39](https://github.com/martinfrancois/seizurecheck/issues/39) describes Trace failures
whose pixels lie far apart. The union bounding box already shown in HTML then covers most
of the frame. [ADR 0046](0046-trace-2024-admits-transitions-through-a-synchrony-gate.md)
counts admitted transitions per pixel, so a failure can cover very few pixels even though
the transitions passed a windowed synchrony gate. The still displays the failure's start.
What rectangle can direct the reader to failing pixels without changing that measurement?

## Decision Drivers

* The display location must refer to pixels in the frame the still shows.
* A viewing aid must not change a verdict, measured area or synchrony admission.
* Equal inputs must give the same rectangle on every thread count and platform.
* Reporting must not retain a second history of pixel masks or frames.

## Considered Options

* Focus the densest failing-pixel window at the first reported frame
* Keep the union bounding box alone
* Focus a later peak and move the still to that frame

## Decision Outcome

Chosen option: "Focus the densest failing-pixel window at the first reported frame", because
it locates the densest failing cluster in the frame the existing still already shows.

For a new reported Trace failure span, use the mask of pixels over the transition-count
limit for its flash kind. Choose the scaled Trace window containing the most of them.
The topmost, then leftmost position wins equal counts. Clip the window's dimensions to
the frame. This is a display choice, not a new interpretation of the proposal. It does
not claim that this rectangle was the synchrony window admitting those transitions.

Keep the focus as the span extends, even when another cluster grows larger. A time-range
analysis selects on its first reported failing frame, after context has established the
counts. Only Trace failures have focus. The core reuses its scratch integral image only
when a reported span opens; no persistent pixel storage is added.

The new optional report field uses source-frame pixel coordinates and schema version 2.8.
Keep the measured `area` unchanged and `Failure.window` reserved for the measured window.
The CLI outlines the focus when present, then falls back to the existing window or bounds.
HTML labels the outline as a display focus so it does not suggest the entire area is inside it.

### Consequences

* Good, because JSON and the still identify the same useful location.
* Good, because earlier unreported failures cannot choose a time-range report's focus.
* Good, because existing verdict, area, span and interpretation digests stay unchanged.
* Bad, because the first frame's focus need not contain later or remote failing pixels.
* Bad, because a new failure needs one extra integral-image scan and window search.

### Confirmation

Public core tests in `tests/flash/focus.rs` cover separated clusters, ties, edge and oversized
windows, later growth, red flashes, time ranges, stated viewing and 1, 2, 3 and 16 threads.
The CLI test `trace_focus_is_the_same_rectangle_in_json_and_the_first_frame_still` checks
both outputs and the unchanged measured area. Report tests check the optional schema field.
Existing result digests exclude this viewing aid and retain every prior pin; a separate
Trace focus digest pins the new metadata. No analysis version changes.

## Pros and Cons of the Options

### Focus the densest failing-pixel window at the first reported frame

Search the actual failing-pixel mask once when opening a reported span, using the same
window dimensions the Trace rule already derives from the viewing condition.

* Good, because the mask and first-frame still refer to the same instant.
* Good, because the existing deterministic window search and scratch storage suffice.
* Bad, because the window can include pixels that did not fail.

### Keep the union bounding box alone

Continue outlining the rectangle enclosing all failing pixels across the span.

* Good, because it contains every failing pixel from that span.
* Bad, because sparse pixels at opposite edges leave almost the whole frame outlined.

### Focus a later peak and move the still to that frame

Track a representative later frame as its cluster grows and request its still instead.

* Good, because the location would describe the strongest concentration of the span.
* Bad, because it changes which instant the report shows and requires another temporal
  selection rule when the peak area and peak concentration occur at different frames.
