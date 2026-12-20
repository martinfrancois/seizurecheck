## Why

A very dark red can meet the red test. A transition count alone gives no clue how
much light the two colours emit on the display model. Issue 426 gives two such examples.

## What changes

Show the luminance of both colours at the start of a red flash failure where the
analysis identifies a pair. Explain when it cannot identify one. Keep every verdict.

## Capabilities

### Modified capabilities

- `flash-analysis` records the two colours of a sampled change.
- `report` gives their luminances in JSON and HTML.

## Impact

The core result and the report gain a field. The JSON schema gains a minor version.
