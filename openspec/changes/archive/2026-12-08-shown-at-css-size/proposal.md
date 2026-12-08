## Why

A web auditor checks content at the size a page shows it, in CSS pixels. seizurecheck took every
file to fill a 1920 by 1080 CSS-pixel display, so a 300 by 200 GIF was measured as if blown up
5.4 times and failed WCAG with a flashing patch that WCAG's 341 by 256 block allows at the GIF's
real size. A full-screen video on a CSS viewport larger than the default could not be checked
either ([issue 404](https://github.com/martinfrancois/seizurecheck/issues/404)). martinfrancois
noted on 2026-12-07 that the option takes the unit in its value, `--shown-at 300x200px`, as the
options of issue 577 do.

## What Changes

- `--shown-at SIZE` takes the width and height in whole CSS pixels at which a web page draws the
  file's picture, such as `300x200px`, read by the parser of ADR 0369 with the unit `px` required.
- WCAG's 341 by 256 block and the Trace proposal's 416 by 416 square are scaled from that size to
  the frame, each direction on its own, and rounded down; WCAG's 0.1 degree for fine patterns
  follows at the smaller scale. The pattern band keeps the default's distances in CSS pixels.
- `--shown-at` with `--screen` or `--distance` ends the run with exit code 2.
- The JSON report's `viewing_condition` gets `source` `shown_at` with the size and the pattern
  distances in CSS pixels; the summary and the HTML report name the size as stated.
- Two interpretations: `window-scales-with-the-size-shown-at` and
  `pattern-distance-at-a-size-shown-at`.
- `--help`, the README and `docs/reading-the-output.md` say which size to state for an image, a
  video with and without a full-screen control, and at which browser zoom.
- Nothing changes without `--shown-at`: no verdict, pinned digest or recorded real-footage result
  moves.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: the `--shown-at` option, its refusals and its summary line.
- `viewing-condition`: a size shown at as a third viewing condition.
- `report`: what a size shown at records.

## Impact

`crates/seizurecheck-core` (viewing condition, pattern band, interpretations),
`crates/seizurecheck-cli` (arguments, quantity, mapping, summary), `crates/seizurecheck-report`
(model, schema, brief and HTML words), ADR 0370 with notes in ADR 0021 and ADR 0106, ADR 0165's
table, `CONTEXT.md`, the architecture pages, the README, `docs/reading-the-output.md` and
`docs/what-a-pass-does-not-cover.md`.
