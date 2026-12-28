## MODIFIED Requirements

### Requirement: A typed unsupported decoding operation is not file damage

When FFmpeg returns `AVERROR_PATCHWELCOME` while decoding, seizurecheck SHALL return the existing
`NotRead` error with the decoding position. It SHALL retain the diagnostic logged for that
file, or the error-code text if there is no diagnostic. Classification SHALL use the typed
return value, not the diagnostic's wording. `AVERROR_INVALIDDATA` SHALL retain its damaged-file
classification. Why: `docs/adr/0255-typed-unsupported-decoding-is-not-damage.md`.

#### Scenario: Legal coefficients beyond the selected decoder's arithmetic

- **WHEN** FFmpeg returns `AVERROR_PATCHWELCOME` for legal MPEG coefficients requiring
  unsupported saturation or IDCT arithmetic
- **THEN** the decoder returns `NotRead`, not `Damaged`
- **AND** the command exits with code 2, gives no verdict and writes neither JSON nor HTML
- **AND** the diagnostic is preserved without describing the file as damaged

#### Scenario: A malformed coefficient escape

- **WHEN** an MPEG coefficient escape has the forbidden encoded level zero and decoding
  returns `AVERROR_INVALIDDATA`
- **THEN** the decoder returns `Damaged` and the command gives no verdict or report

#### Scenario: A supported boundary coefficient

- **WHEN** a legal MPEG-2 escape reconstructs to coefficient 2047 with supported IDCT arithmetic
- **THEN** decoding yields every frame and preserves the pinned decoded samples
