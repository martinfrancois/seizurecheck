# Design

## Context

The JSON report and its input model exist (`docs/adr/0061-report-crate-has-its-own-input-model.md`).
ADR 0027 promises the HTML report and its contents; ADR 0028 sets its contrast, themes and links.
The core can't produce still frames yet, and the report crate must not decode video, so the
caller passes the frames in.

## Goals / Non-Goals

**Goals:**

- `Report::to_html(&stills)` writes one HTML file from the same model as the JSON.
- A reader who isn't an engineer sees on the first screen which rule sets failed and why, with
  numbers first.
- Nothing on the page loads from elsewhere or moves, and the tests can prove it.

**Non-Goals:**

- Choosing which frames to show and decoding them; the command line does that.
- Writing the file from the command line, and its options.
- A theme switch, which would need a script.

## Decisions

- **A compile-time `askama` template** in `crates/seizurecheck-report/templates/report.html`, with a
  `view` module that turns the model into strings and coordinates. Considered: `format!` calls
  (escaping by hand) and a runtime engine (errors show only when a report is written). Recorded in
  `docs/adr/0062-html-report-is-one-templated-file-with-stills-from-the-caller.md`.
- **Still frames come in as 8-bit RGB pixels** (`Still`, `StillImage`) and leave as PNG `data:`
  addresses, encoded with `png` and `base64`. A still for a failure that doesn't exist, with
  pixel data that doesn't match its size, or with an outline outside it, is refused.
- **Charts are inline SVG** on a 1000-unit width: a timeline with failures in the top row and
  warnings in the bottom row, and a step line per kind of count with one line per distinct count
  limit. Each limit line has its own dash pattern. Every span, the highest count and the scale are
  also written as text.
- **The count limits join the model** as `count_limits` on each rule set, so a passing rule set's
  chart can show its limit too. The JSON gains the field and `schema_version` goes to `1.1`, a
  minor change under ADR 0060. Two limits for one kind are refused.
- **One palette** in `src/html/palette.rs`, written into CSS variables for both themes, with unit
  tests that check every foreground on every background at 7:1. The still-frame outline is a white
  and a black stroke, recorded in `docs/adr/0063-still-frame-outline-is-a-white-and-a-black-stroke.md`.
- **Numbers are formatted from integers**: times round down to the hundredth of a second, shares
  round half up to one decimal, and sizes get thousands separators, so every platform writes the
  same digits.
- **A checked-in example page**, `tests/data/example-report.html`, written from the test fixtures
  and compared byte for byte. Setting `SEIZURECHECK_WRITE_EXAMPLE_HTML=1` while running the test
  rewrites it.

## Risks / Trade-offs

- [Large stills make the file large] → the caller chooses the frames and their size; the crate
  embeds what it gets.
- [A screen reader gets little from the SVG] → each chart has a label, and the spans and counts are
  listed as text beside it.
- [The outline reaches 4.58:1, not 7:1, against the worst pixel] → recorded in ADR 0063 with the
  reason no single colour does better.
