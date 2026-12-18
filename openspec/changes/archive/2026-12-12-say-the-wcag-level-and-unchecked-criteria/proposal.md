## Why

A pass of the WCAG rule set is a pass of Success Criterion 2.3.1, Level A, alone, but no
user-facing text says so: an auditor in a hurry reads "WCAG: pass" and takes it for the other
criteria too. 2.3.2 Three Flashes has no area or brightness threshold, so content that passes
2.3.1 because its flashes are small or dim can still fail 2.3.2. 2.2.2 Pause, Stop, Hide applies,
whether or not it flashes, to content shown next to other content that moves, blinks or scrolls by
itself for more than 5 s, or updates by itself ([issue 413](https://github.com/martinfrancois/seizurecheck/issues/413)).

## What Changes

- The HTML report says under the WCAG verdict: "Success Criterion 2.3.1, Level A. 2.3.2 and
  2.2.2 are not checked."
- The WCAG digest, the README table row for WCAG and the page of what a pass does not cover say
  the same, name 2.3.3 too, and link issue 393 for the 2.3.2 rule set.
- The summary on standard output stays as it is.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `report`: the WCAG verdict says the level of its success criterion and which criteria it does
  not check.

## Impact

`crates/seizurecheck-report/src/html/view.rs`, its `tests/html.rs` and
`tests/data/example-report.html`; `docs/standards/wcag-2-3-1.md`, `README.md` and
`docs/what-a-pass-does-not-cover.md`. The JSON report, the summary and the analysis do not
change.
