# Decision review

## Does this change make a lasting decision?

Yes, one. The last frame of a video lasts until the end the file states, which the caller passes
to `Analyzer::finish_at`, and after a time range until the end of the margin after it.

## Decision records of this change

- Added docs/adr/0214-the-last-frame-lasts-as-long-as-the-file-says.md: the second finishing
  call, the end after a time range, and the options of an optional end, a repeated frame from the
  decoder and keeping the last interval.

## Records in force that this change relies on

- docs/adr/0032-tool-version-and-analysis-version-per-standard.md
- docs/adr/0078-animated-images-are-analysed-as-loops.md
- docs/adr/0098-a-pattern-counts-once-it-has-been-on-screen-for-half-a-second.md
- docs/adr/0149-extended-flashing-is-timed-on-whole-frames.md, which ADR 0214 narrows
- docs/adr/0154-the-command-checks-a-time-range-given-with-from-and-to.md
