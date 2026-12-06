# Design

## Context

The counting stage of a rule set holds, for each pixel, the frames of its newest runs, and the
admitted transitions of the frame it counts. The flash area is measured on bands of 16 rows
(ADR 0124). A failure is an unbroken span of frames whose findings are joined frame by frame. The
report has its own model, and the mapping of the command turns the core's result into it
(ADR 0061).

The analysis keeps counting as it does. This design adds a measurement next to the flash area
and carries it to the report.

## Goals / Non-Goals

**Goals:**

- Two whole numbers on each failure for luminance flashes, the same on any number of threads.
- Words in the reports that say what was measured, that seizurecheck counts these transitions as
  flashing whatever makes them, and that the still frames show which it is.
- No verdict, failure, area, count or analysis version changes.

**Non-Goals:**

- Telling motion from flashing. One eighth is the point from which the report names the
  interpretation, and flashes in a picture that moves fast lie on both sides of it.
- Balanced transitions for red flashes and scene changes.
- A warning or a still frame of its own.

## Decisions

### Where the numbers are counted

The counting stage counts them when it measures the flash area of a frame, for a stage of
luminance flashes whose frame has an admitted transition and whose rings hold a pixel over the
flash limit. Each band of rows counts the rising and the falling transitions of the pixels over
the limit per box. A box can lie in several bands, so the counts of all bands are added per box,
in the order of the bands, before any box is held against the balance limit. The numbers of a
frame are then the transitions of all boxes and the transitions of the boxes that balance.

The side of a box is the width of a window of 128 by 128 CSS pixels under the default viewing
condition: `floor(128 * max(width / 1920, height / 1080))`, at least one pixel. A stated screen
does not change it, because the box is no part of the viewer's vision. The balance limit is the
`BalanceLimit` of 1/4 that the two candidates of ADR 0140 and ADR 0156 measured with.

Rule sets that share a counting stage share the numbers. A stand-in stage counts for itself.

### How the numbers reach a failure

A frame's numbers travel with the frame's flash area to every rule that reads the stage. A
failure takes the numbers of its first frame and adds those of each frame that extends it. The
gate of a time range drops the frames outside the range before they reach a failure, so a
failure of a time range adds up its own frames. Under the relaxed tier of the NHK/JBA guideline
each of the three tier limits gets the numbers of the pixels over the flash limit, measured once
per frame. Failures for red flashes and for scene changes carry none.

### The interpretation

`motion-counts-as-flashing` is a seventh kind of condition for an interpretation: a result
lists it when one of its failures has at least an eighth of its transitions balanced. Every rule set
names it among its interpretations, and the failure names it too. `rests_on_interpretation`
stays false, because seizurecheck does not know whether the failure would be one without motion.

### The report

- Model: `Failure.balanced_transitions`, null or an object with `transitions` (at least 1),
  `balanced` and `share`. The constructor refuses more balanced transitions than transitions,
  and `Report::new` refuses the numbers on any failure but one for luminance flashes.
- The report model holds no limit of one eighth. The analysis decides whether a failure names the
  interpretation, and the report shows the share where a failure names one.
- HTML: a paragraph under the measurements of a failure that names interpretations without
  resting on them: the share, then the words of each interpretation. The share is rounded down
  to a tenth of a percent with whole numbers, so that it never reads larger than it is.
- Summary: the same sentence as one more part of the failure's line, and the interpretation in
  the list after the rule sets, which was there already for every listed interpretation.

### Words

- On the failure: "61% of the transitions of this failure are balanced." On the failure's line of
  the summary, which prints the interpretation's words far below it: "61% of the transitions of
  this failure are balanced, and seizurecheck counts them as flashing whatever makes them".
- The interpretation: "Transitions are balanced where about as many pixels turned brighter as
  darker in the same frame. Motion makes such transitions, and so do lights that are lit in turn
  and noise. seizurecheck counts all of them as flashing. The still frames of the HTML report show
  which it is."

## Risks / Trade-offs

- One more pass over the transitions of a frame per counting stage of luminance flashes, on the
  frames that have a transition and a pixel over the limit. The time is measured in ADR 0158.
- A reader can take a high share for "this is motion". The words name lights that are lit in
  turn and noise too, and the user documentation gives a real flash that carries the words.
- The pull request for the lifetime of a run's direction changes the same counting file. This
  change adds a view of the rings and touches no line of the run logic.

## Migration Plan

Readers of schema 2.1 keep working: the change adds one field to a failure and one
interpretation.
