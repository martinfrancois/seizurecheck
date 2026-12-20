# Proposal

## Why

[Issue 621](https://github.com/martinfrancois/seizurecheck/issues/621) shows that WCAG 2.3.1 and
the Trace Center 2024 proposal can pass a flash that breaks their limit when the 10 degree field
does not cover whole pixels of the file. The window was the field rounded down, so it left out
the part of a pixel the field reaches into. A 100 by 256 file whose columns 0 to 19 and 80 to 99
flash passed WCAG, while the field at column 0 holds 25.8% flashing.

## What Changes

- **BREAKING** A window is its 10 degree field rounded up to whole pixels, so it holds every pixel
  the field reaches into. The area limit is the rule's share of the field's own area, rounded to
  whole pixels so that the comparison stays exact. This holds under the default viewing
  condition, a stated screen and a size shown at, and verdicts of WCAG and Trace change wherever
  the field does not cover whole pixels. Their analysis versions rise.
- **BREAKING** The JSON report's window of a rule set gains `field_pixels`, the field's area in
  whole pixels, and the limit of an area in a window is the rule's share of the field given as a
  share of the window's pixels. The HTML report names the field's pixels beside the window.
- The documented limit that a window rounded down can pass such a flash goes away.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `viewing-condition`: the window holds its field, and the limit is a share of the field.
- `wcag-2-3-1`: the luminance and red flash areas are a share of the window's field.
- `trace-2024-proposal`: a transition counts against the share of the window's field, and the
  display focus has the size of the window rounded up.
- `flash-analysis`: a failure's region is the window's field, and the windows and focuses of the
  red scenarios have the size of the window rounded up.
- `report`: the window gives the field's pixels, and its limit is a share of the field.

## Impact

`crates/seizurecheck-core` (the viewing condition and every use of a window), the report crate's
`WindowSize`, the command's mapping, the JSON schema, the documentation of windows, and the
analysis versions of WCAG 2.3.1 and the Trace Center 2024 proposal.
