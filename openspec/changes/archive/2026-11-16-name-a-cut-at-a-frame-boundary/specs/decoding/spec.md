## ADDED Requirements

### Requirement: A hole in display order near the end of a stream that states no length

For an elementary stream or an MPEG transport or program stream, the decoder SHALL note that its
format states no length. When it decodes an H.264, HEVC, MPEG-1 or MPEG-2 video stream of such a
file to its end, it SHALL also note how many pictures a hole in display order near the end leaves
out, where the steps of display order are even everywhere else. Why:
`docs/adr/0217-a-cut-at-a-frame-boundary-of-a-stream-that-states-no-length-is-named.md`.

#### Scenario: A stream cut after a picture shown later

- **WHEN** an H.264, HEVC or MPEG-2 elementary stream with B pictures is cut after a picture
  coded ahead of two pictures shown before it
- **THEN** the decoder yields the pictures before the cut and no error, and notes that the hole
  leaves out 2 pictures

#### Scenario: A complete stream with B pictures

- **WHEN** the same streams are decoded whole
- **THEN** the decoder notes that the format states no length, and no hole

#### Scenario: A format that states its length

- **WHEN** an MP4 or Matroska file is decoded
- **THEN** the decoder notes nothing about its length

#### Scenario: Another format that states no length

- **WHEN** an Ogg file is decoded
- **THEN** the decoder notes nothing about its length
