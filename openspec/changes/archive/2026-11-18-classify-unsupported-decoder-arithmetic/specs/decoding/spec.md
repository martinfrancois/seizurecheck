## ADDED Requirements

### Requirement: A typed unsupported decoding operation is not file damage

When FFmpeg returns `AVERROR_PATCHWELCOME` while decoding, seizurecheck SHALL return the existing
`NotRead` error with the decoding position. It SHALL retain the diagnostic logged for that
file, or the error-code text if there is no diagnostic. Classification SHALL use the typed
return value, not the diagnostic's wording. `AVERROR_INVALIDDATA` SHALL retain its damaged-file
classification. Why: `docs/adr/0255-typed-unsupported-decoding-is-not-damage.md`.

#### Scenario: Legal coefficients beyond the selected decoder's arithmetic

- **WHEN** the decoder returns `AVERROR_PATCHWELCOME` for legal MPEG coefficients requiring
  unsupported saturation or IDCT arithmetic
- **THEN** the public API returns `NotRead`, not `Damaged`
- **AND** the command exits with code 2, gives no verdict and writes neither JSON nor HTML
- **AND** the diagnostic is preserved without describing the file as damaged

#### Scenario: A malformed coefficient escape

- **WHEN** an MPEG coefficient escape has the forbidden encoded level zero and decoding
  returns `AVERROR_INVALIDDATA`
- **THEN** the public API returns `Damaged` and the command gives no verdict or report

#### Scenario: A supported boundary coefficient

- **WHEN** a legal MPEG-2 escape reconstructs to coefficient 2047 with supported IDCT arithmetic
- **THEN** decoding yields every frame and preserves the pinned decoded samples

## MODIFIED Requirements

### Requirement: A refusal says whether the file is damaged or its layout is not read

For MPEG-1/2 outside the supported set, the error SHALL name the layout not read. It SHALL
report damage for a sequence error code, an incomplete element, missing coded picture area,
or a decoding error other than typed unsupported decoding. Typed unsupported decoding SHALL
be not read, not damage. Why:
`docs/adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md`.

#### Scenario: A layout that is not read

- **WHEN** a picture of an MPEG-2 stream is coded as a field picture
- **THEN** the error reads "seizurecheck does not read the layout of the video at frame 1, at or
  shortly before the packet at byte 290: a picture coded as one field of a frame (a field
  picture)"

#### Scenario: A picture cut short

- **WHEN** a picture of an MPEG-2 stream lacks the slice of its last macroblock row, and
  another picture or a sequence end code follows it
- **THEN** the error says the file is damaged and that the last macroblock row of a picture has
  no slice

#### Scenario: A part of a picture that no slice codes

- **WHEN** the first slice of a picture does not start in its first macroblock row, or an
  MPEG-2 picture lacks the slice of a macroblock row that is not its last
- **THEN** the error says the file is damaged and that part of the picture is not coded

#### Scenario: A sequence error code

- **WHEN** a stream holds a sequence error code
- **THEN** the error says the file is damaged

#### Scenario: The last slice of an MPEG-1 picture is missing

- **WHEN** an MPEG-1 picture lacks its last slice
- **THEN** the error says the file is damaged and quotes what FFmpeg reports
