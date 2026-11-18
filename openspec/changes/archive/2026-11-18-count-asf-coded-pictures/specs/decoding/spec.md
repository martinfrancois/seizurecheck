## MODIFIED Requirements

### Requirement: An ASF file whose data packets hold more frames than FFmpeg reads

The decoder SHALL refuse an ASF file when an independent count of complete selected-video
pictures exceeds the picture count in FFmpeg's packets. The count SHALL include supported H.264, HEVC,
MPEG-4 Part 2 and MPEG-2 picture layouts and exclude header-only objects. ADR 0243 defines
the bounded reading. Layouts without an independent count SHALL remain documented.

#### Scenario: A file of `asfmux` of which FFmpeg reads 2 of 3 frames

- **WHEN** a data packet holds 3 frames but its stated padding makes FFmpeg read 2
- **THEN** 2 frames are yielded and a not-read error names 3 held frames and 2 read frames

#### Scenario: Parsed codecs lose pictures after overstated padding

- **WHEN** an ASF file holds complete H.264, HEVC, MPEG-4 Part 2 or MPEG-2 pictures that
  FFmpeg silently skips after overstated padding
- **THEN** decoding ends with a not-read error naming both counts

#### Scenario: A complete file contains objects without pictures

- **WHEN** an otherwise readable ASF file holds codec headers or MPEG-2 zero stuffing in
  separate objects and FFmpeg reads every picture
- **THEN** those objects add no pictures and the completeness check does not refuse the file

#### Scenario: Objects span data packets

- **WHEN** a selected-video object spans consecutive payload fragments with matching offsets
- **THEN** its picture headers are counted after the complete object is assembled

#### Scenario: An ASF file FFmpeg reads whole

- **WHEN** an ASF file whose frames FFmpeg all reads is decoded, or one written to a pipe and cut
  at a packet boundary
- **THEN** every frame is yielded and no error
