## MODIFIED Requirements

### Requirement: MPEG-2 in MXF and MOV passes the header checks of a transport stream

The field model SHALL admit an MPEG-2 picture in MXF or MOV only when the headers of every
picture sent to the decoder so far pass the checks of the transport stream path and state the
container's frame rate. For a frame coded as two field pictures in one packet, the model SHALL
check both pictures for a non-zero pan-scan offset and, in 4:2:0, require each picture's
`chroma_420_type` to match its `progressive_frame` flag. Refer to ADR 0368 and ADR 0414.

#### Scenario: MPEG-2 field pictures in a transport stream, MXF or MOV

- **GIVEN** an MPEG-2 stream of frames coded as two field pictures in a transport stream, MXF or MOV
  whose headers pass the transport stream checks and whose two field pictures are centered
- **WHEN** the field model opens it
- **THEN** it admits the pictures, taking the field order from the parity of the first coded field
  picture, and emits two field samples per source picture (ADR 0414)

#### Scenario: MPEG-2 field pictures with a pan-scan offset on the second field

- **GIVEN** an MPEG-2 frame coded as two field pictures whose first field picture is centered and
  whose second field picture carries a non-zero pan-scan offset in its picture display extension
- **WHEN** the MPEG-2 syntax reader checks the packet
- **THEN** it clears the presentation proof for that frame so the field model refuses it

#### Scenario: Only the second field picture has the wrong 4:2:0 chroma flag

- **GIVEN** a pair of centered MPEG-2 field pictures in 4:2:0 with `chroma_420_type` different
  from `progressive_frame` on the second picture alone
- **WHEN** the MPEG-2 syntax reader checks the packet
- **THEN** it accepts the frame for the stored-picture measurement and clears the presentation
  proof for the field measurement
