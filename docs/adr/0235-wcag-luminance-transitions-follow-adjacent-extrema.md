---
status: accepted
date: 2026-11-18
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers]
---

# WCAG luminance transitions follow adjacent extrema

## Context and Problem Statement

[Issue 181](https://github.com/martinfrancois/seizurecheck/issues/181) reproduces whole-frame
3.75 Hz flashing between black and 31 cd/m2 that passes every rule set. No part of its rise
reaches the critical difference within the borrowed 66 ms duration.

[WCAG 2.2, definition of general flash and red flash thresholds, Note 2](https://www.w3.org/TR/WCAG22/#dfn-general-flash-and-red-flash-thresholds)
measures changes between neighbouring extrema. It states no duration cutoff. The Trace Center
2024 proposal explicitly excludes slow changes. Should that exclusion override WCAG's own
luminance definition?

## Decision Drivers

* An explicit definition in the selected standard takes precedence over a borrowed rule.
* A slow change must not require a history of every frame it crosses.
* A time range must retain the same preceding turning point as whole-file analysis.
* Red colour trajectories and standards without the adjacent-extrema definition need separate decisions.

## Considered Options

* Track adjacent luminance extrema for WCAG
* Keep the shared 66 ms duration
* Extend the shared frame history

## Decision Outcome

Chosen option: "Track adjacent luminance extrema for WCAG", because it follows WCAG's own
definition with constant storage per pixel. This narrows ADR 0194 for WCAG luminance alone.

For each pixel, retain its previous sample, direction and the turning point at which that
direction began. Equal samples preserve the direction and turning point but emit no transition.
A reversal replaces the direction only after its difference from the current extreme reaches
the critical difference. Smaller reversals preserve the larger excursion. This interpretation
keeps a small dip from hiding an otherwise qualifying flash, as the existing public regression
`a_small_dip_inside_a_rise_does_not_hide_the_rise` requires. A changing sample at a new extreme emits a
transition when its difference from the turning point reaches the existing critical difference.
The existing admission and run-counting rules still apply.

WCAG range analysis reads from the first input frame. No finite margin guarantees that it
contains the turning point of a rise that has not reversed. The result still reports only the
requested range. Red transitions retain the 66 ms interpretation, stated as applying to red
only. The other five rule sets retain their current duration rule; issue 181 remains open for
those decisions and red trajectories.

### Consequences

* Good, because the slow triangle fails WCAG without storing a growing frame history.
* Good, because repeated samples preserve the turning point and the displayed sequence's verdict.
* Bad, because analysing a late WCAG time range also analyses its preceding frames.
* Neutral, because the critical difference filters small reversals as well as deciding which excursions count.

### Confirmation

Run `ci/run cargo test -p seizurecheck-core --test flash`. The slow-triangle, fade, frame-rate and
time-range tests exercise the public Analyzer. Record the Trace digests and real-footage
results with WCAG's new analysis version; inspect changed verdicts rather than copying old
results under a new version.

## Pros and Cons of the Options

### Track adjacent luminance extrema for WCAG

Each pixel keeps the start of its current rising or falling change, with no age cutoff.

* Good, because it follows the selected text and uses bounded memory.
* Bad, because the extra state and full preceding range context cost memory and processing time.

### Keep the shared 66 ms duration

Every rule set keeps the Trace proposal's time limit.

* Good, because existing result recordings remain unchanged.
* Bad, because the slow triangle passes WCAG despite its explicit extrema definition.

### Extend the shared frame history

Compare the newest sample against frames from a longer fixed interval.

* Bad, because any fixed duration still excludes slower changes.
* Bad, because retained frame planes grow with the interval and frame rate.
