# Decision review

## Does this change make a lasting decision?

Yes. It decides which frames of a failure the HTML report shows and where they come from, and where
the pixels of the marked picture come from.

## Decision records of this change

- Added [ADR 0454](../../../../docs/adr/0454-a-failure-shows-its-first-and-its-last-frame.md): a
  failure shows its first and its last frame, and the analysis keeps the last frame of a flash
  failure. It narrows ADR 0108 and ADR 0393.
- Added [ADR 0511](../../../../docs/adr/0511-the-report-marks-the-pixels-over-the-limit-from-a-second-count.md):
  the pixels over the limit come from a second count that must agree with the first. It narrows
  ADR 0108.

## Records in force that this change relies on

- [ADR 0062](../../../../docs/adr/0062-html-report-is-one-templated-file-with-stills-from-the-caller.md)
  keeps the page free of motion and takes its pictures from the caller.
- [ADR 0028](../../../../docs/adr/0028-html-report-follows-the-owners-ui-standards.md) sets the
  contrast the marks must reach.
- [ADR 0397](../../../../docs/adr/0397-keyframe-seeking-replay-and-still-capture.md) seeks to the
  frames that are read again.
- [ADR 0465](../../../../docs/adr/0465-a-flash-that-moves-is-counted-over-the-whole-frame.md) counts
  the moving flashes the report does not mark.
