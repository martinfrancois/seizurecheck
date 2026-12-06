# Proposal

## Why

[Issue 137](https://github.com/martinfrancois/seizurecheck/issues/137) retains a missed diagonal oscillation: sampled boundaries reverse on different frames, and the earlier turn expires before enough of the admitted pattern is classified as changing. Extending aggregate marks alone transfers old motion evidence to replacement stripes.

## What Changes

- Retain an observed instantaneous reversal for one second only while its direction, edge kind and selected support remain associated with both opposing observations.
- Keep the existing half-second aggregate motion and pulse paths. Treat the extra lifetime as an explicit detector interpretation, not a duration supplied by a standard.
- End extra eligibility when the selected support loses unique bidirectional stripe correspondence. Preserve boundary crossings within the existing geometric tolerance.
- Include the extra finite retention in range margins and document the existing pattern boundary limitation.
- Raise the four pattern-bearing analysis versions and retain regression evidence for missed oscillation, replacement, ordinary drift and exact expiry.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis`: eligible observed-turn lifetime, support continuity and finite range context.

## Impact

The change affects core pattern motion, its range-margin contribution, pattern tests and the four pattern-bearing rule sets. Reports retain their schema and existing interpretation disclosures. The implementation adds bounded per-tile state and correspondence work; measured cost and unchanged negative controls are adoption gates. Decoder behavior and flash detection are unchanged.
