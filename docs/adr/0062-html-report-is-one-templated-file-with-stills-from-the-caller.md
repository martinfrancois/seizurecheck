---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The HTML report is one templated file, with still frames from the caller and charts in SVG

## Context and Problem Statement

[ADR 0027](0027-command-defaults-exit-codes-and-report.md) promises a self-contained HTML report
with a timeline per rule set, a chart of the flash count over time and still frames of each
failure, and says the report never plays the video or animates anything.
[ADR 0028](0028-html-report-follows-the-owners-ui-standards.md) asks for AAA contrast in a light
and a dark theme. Every value from the input file must reach the page as text, never as markup.
How does the report crate write the page, and where do the still frames come from?

## Decision Drivers

* The file must open offline and load nothing.
* Nothing on the page may move, and a reviewer must be able to check that from the output alone.
* A file name or colour description from the input must never add markup.
* Equal input must give equal bytes.
* The report crate must not depend on a video decoder
  ([ADR 0061](0061-report-crate-has-its-own-input-model.md)).

## Considered Options

* A compile-time template, still frames passed in as pixels, charts as inline SVG
* HTML built with `format!` calls in Rust code
* A runtime template engine, such as Tera or Handlebars
* A charting library that draws with a script

## Decision Outcome

Chosen option: "A compile-time template, still frames passed in as pixels, charts as inline SVG",
because the template is checked when the crate builds, escapes every value by default, and keeps
the page's markup in one file a reviewer can read.

How the page is built:

- The template is `crates/seizurecheck-report/templates/report.html`, compiled by `askama`, which
  escapes every value unless the template marks it safe; this template marks none.
- The caller passes each still frame as 8-bit RGB pixels with its size, the failure it belongs to
  and the area to outline. The crate encodes it as a PNG with the `png` crate and embeds it as a
  `data:` address. A PNG without an animation chunk can't move, and the crate decodes no video.
- The timeline and the count chart are inline SVG drawn from the model: rectangles and step lines
  on a 1000-unit width, with labels and the full list of spans in text beside them, so the chart
  is never the only place a number appears.
- The colours come from `src/html/palette.rs` as CSS variables, and `prefers-color-scheme` picks
  the theme. The page has no theme switch, because a switch needs a script.
- The page holds no script, no `<link>`, no `<img>`, no `style` attribute and one `<style>`
  element, so a test can check the whole page for anything that loads or moves.
- `tests/data/example-report.html` is written from the test fixtures and compared byte for byte,
  so a template change shows in review as a diff of the page and the file can be opened in a
  browser.

### Consequences

* Good, because escaping can't be forgotten in one place: it is the template's default.
* Good, because a test can prove the page loads nothing and holds nothing that animates.
* Good, because the crate stays free of video decoding.
* Bad, because the command line must pick the frames to show and convert them to 8-bit RGB.
* Bad, because the stills make the file larger: a 1920 x 1080 PNG can take a few megabytes.
* Bad, because a reader can't switch theme on the page; the browser or system setting decides.

### Confirmation

`cargo test -p seizurecheck-report --test html` checks that the page loads nothing, never animates,
escapes values from the file, opens with the verdicts and is equal to the checked-in example. The
palette's unit tests check every colour pair in both themes against 7:1.

## Pros and Cons of the Options

### A compile-time template, still frames passed in as pixels, charts as inline SVG

`askama` turns the template into Rust code when the crate builds.

* Good, because a missing field or a typo in the template fails the build.
* Good, because values are escaped by default.
* Bad, because it adds `askama` and its parser crates to the build.

### HTML built with `format!` calls in Rust code

The page is assembled from strings in Rust.

* Good, because it needs no dependency.
* Bad, because every value must be escaped by hand, and one missed call is an injection.
* Bad, because the page's structure is spread across many functions.

### A runtime template engine, such as Tera or Handlebars

The template is read and parsed when the report is written.

* Good, because the template could change without a rebuild.
* Bad, because a template error shows only when a report is written.
* Bad, because nothing needs to change the template after a build.

### A charting library that draws with a script

A JavaScript library draws the charts in the browser.

* Good, because it gives tooltips and zooming.
* Bad, because a script can animate, and ADR 0027 rules out anything that moves.
* Bad, because the library would have to be embedded to keep the file offline.

## More Information

The palette and its contrast tests are in `crates/seizurecheck-report/src/html/palette.rs`. The
outline on still frames is in
[ADR 0063](0063-still-frame-outline-is-a-white-and-a-black-stroke.md).
