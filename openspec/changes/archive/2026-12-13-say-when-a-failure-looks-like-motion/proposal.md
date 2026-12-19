## Why

Issue 396 asks for a note under each failure that says whether it looks like camera motion, from
attempt 6 of issue 37, without changing the verdict. Harmless motion can fail a rule set, and the
reader now has to judge it from still frames alone.

## What Changes

* The balanced-transitions note of a luminance flash failure gains a motion share: the share of
  its transitions whose change a shift of the frame before explains, over content that does not
  repeat within five steps along it. It is a share of transitions, not of an area, and every
  report form says so.
* The note names the reading `motion-over-non-repeating-content` in the summary, the JSON and
  the HTML report.
* The motion step runs only on failing frames, in the analysis bands.
* No verdict, failure, area or count changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `report`: a luminance flash failure's balanced-transitions note also gives the share of its
  transitions that look like motion over non-repeating content, under the reading
  `motion-over-non-repeating-content`.

## Impact

- `seizurecheck-core`: the per-frame balanced measurement also counts motion transitions.
- `seizurecheck-report`: `balanced_transitions` gains a `motion` object (or null); the HTML
  words and the terminal summary print the share. The schema stays 1.0 before the first release.
- `seizurecheck-cli`: maps the core count into the report; `BalancedTransitions::new` in
  `seizurecheck-report` gains the motion count.
