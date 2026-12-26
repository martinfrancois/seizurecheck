## Why

[Issue 15](https://github.com/martinfrancois/seizurecheck/issues/15) includes refusal of cinema-white P3. H.273 defines its primary chromaticities and
native white separately from transfer, matrix and range. Substituting P3-D65 would change
photometry. The evidence in [the source audit](../../../../docs/research/dci-p3.md) supports a bounded acceptance decision.

## What Changes

- Add cinema-white P3 as a distinct primary set with its own integer XYZ matrix and weights.
- Decode SMPTE431 without replacing the independently stated transfer, matrix or range.
- Retain existing explicit SDR display interpretations and native-white PQ scaling.
- Refuse analysis of cinema-white P3 with HLG because its display model is not established.
- Preserve all previously accepted results and original reference expectations.

## Capabilities

### New Capabilities

### Modified Capabilities

- `photometry`: measure cinema-white P3 under SDR/PQ; reject its HLG analysis combination.
- `decoding`: recognize SMPTE431 independently of other colour tags.

## Impact

Core colour constants, analysis setup, decoder tag mapping and CLI colour labels change.
Generated fixtures and public tests cover native white, independent tags, source samples,
command reports and the unsupported HLG combination. XYZ and ST428 transfer remain refused.
