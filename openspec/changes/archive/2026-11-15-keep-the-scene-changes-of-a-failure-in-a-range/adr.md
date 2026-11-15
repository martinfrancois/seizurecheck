# Decision review

## Does this change make a lasting decision?

Yes. It decides which frames the area of a failure for scene changes comes from when a time range
starts inside the failure. The issue named two other ways, an area from the counting window and a
note in the report, and the code alone does not say why they lost.

## Decision records of this change

- Added docs/adr/0173-a-scene-change-failure-in-a-time-range-takes-its-area-from-its-frames-before-the-range-too.md:
  the area is the largest scene change of all the failure's frames the analysis read, the margin
  before the range included.
- Changed docs/adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md: a note under
  its title that ADR 0173 narrows how a failure for scene changes takes its area in a range.

## Records in force that this change relies on

- ADR 0087: a failure for scene changes and what it holds.
- ADR 0157: a time range is analysed with margins, and a failure that began before it is reported
  from its first frame.
