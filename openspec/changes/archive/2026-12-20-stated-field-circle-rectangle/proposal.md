## Why

On a stated screen WCAG measures the 10 by 7.5 degree rectangle of technique G176 and the Trace
Center 2024 proposal the square with the area of a 10 degree circle. The field both rule sets put
their limit on is round, and a narrow column through its middle fills a quarter of it before it
fills a quarter of either window. On a 1920 by 1080 frame on 509 by 286 mm seen from 711 mm,
full-height columns of 93 to 117 pixels passed WCAG and 93 to 103 passed Trace
([issue 612](https://github.com/martinfrancois/seizurecheck/issues/612)).

## What Changes

- On a stated screen WCAG also measures a rectangle as high as the 10 degree circle and of its
  area, standing up, and the Trace proposal measures it standing up and lying down. A frame fails
  when it fails in any window of the rule set. On the screen above the rectangle is 368 by 469
  pixels: a full-height column fails WCAG from 93 columns and Trace from 92, and a full-width band
  fails Trace from 92 rows.
- A result lists the other windows next to its own, and names the interpretation
  `ten-degree-field-also-as-tall-as-the-circle`. A failure found in another window reports its
  area as a share of that window. The JSON report gives the other windows in `other_windows`,
  `schema_version` goes from 1.0 to 1.1, and the HTML report names every window.
- The analysis versions of WCAG 2.3.1 and the Trace proposal go up. The default viewing condition
  and a size shown at do not change.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `viewing-condition`: the windows of a stated screen.
- `flash-analysis`: the area of a failure across windows of different sizes.
- `report`: the other windows of a rule set and `schema_version` 1.1.

## Impact

`crates/seizurecheck-core` (the fields of the two rule sets, the states of the other windows, the
join of their failures, the interpretation, the analysis versions), `crates/seizurecheck-cli`
(the area of a failure found in another window, the other windows in the report),
`crates/seizurecheck-report` (the field `other_windows`, the schema, the HTML words), ADR 0445 with notes in ADR 0367 and ADR 0070,
ADR 0165's table, `docs/README.md`, `CONTEXT.md` and `docs/what-a-pass-does-not-cover.md`.
