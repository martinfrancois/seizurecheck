# Design

## Context

Balanced transitions are already measured per failing frame and carried to the summary, the JSON
report and the HTML report, and they already name the interpretation that motion counts as
flashing. Issue 37 attempt 6 measured, per tile and frame, whether a shift of the frame before
explains a change over content that does not repeat within about five steps along the shift. It
lets every harmless clip of the reference set pass but misses a blurred laser grid, so it may
inform a reader and may not decide a verdict
([ADR 0140](../../../../docs/adr/0140-motion-stays-in-the-flash-count.md),
[ADR 0158](../../../../docs/adr/0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md)).

## Goals / Non-Goals

**Goals:**

- Add the motion share to the balanced-transitions note, as a share of the failure's transitions.
- Run the motion step only on frames of a failure, in the existing bands of 16 rows.
- Change no verdict, failure, area or count.

**Non-Goals:**

- Decide any verdict, failure or interpretation from the motion share.
- Measure a share of an area: a pixel that changes in several frames gives one transition per
  frame, so every report form says "transitions" where it prints the share.
- Tell real flashes on a moving picture from motion alone.

## Decisions

The motion share sits beside the balanced transitions and is counted in the same per-frame
measurement: each tile searches every whole-pixel shift up to its reach against the frame before, keeps a
non-zero best shift within a quarter of the critical difference only when the frame before
that matches under the same shift (backward check), and explains nothing when the picture
repeats within five steps along or against that shift. [ADR 0408](../../../../docs/adr/0408-a-failure-says-what-share-looks-like-motion-over-non-repeating-content.md)
records why this place was chosen over a top-level field and over a new interpretation.

## Risks / Trade-offs

- The repeat test cannot tell a blurred laser grid from non-repeating content, so the note can
  be silent or low on a real hazard; the words name the reading so a reader can check.
- A tile is a quarter of a box, so a change smaller than a tile can be missed; the note is
  informational only.
