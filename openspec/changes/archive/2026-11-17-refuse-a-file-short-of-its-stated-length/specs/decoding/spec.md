## ADDED Requirements

### Requirement: A file that falls short of the length its container states

The decoder SHALL end with a damage error where an AVI, IVF, FLV, ASF, Ogg or NUT file falls
short of what its container states about the whole file: its index, frame count, file size,
count of data packets or end-of-stream flag. Why:
`docs/adr/0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md`.

#### Scenario: A file cut before its last frame

- **WHEN** an AVI, IVF, FLV, ASF, Ogg or NUT file of 3 frames is cut at the packet boundary
  before its third frame
- **THEN** decoding ends with a damage error, whose message for an AVI, IVF, FLV, ASF or Ogg
  file names what the container states

#### Scenario: A complete file

- **WHEN** the complete files are decoded
- **THEN** every frame is yielded and no error

#### Scenario: A file written to a pipe

- **WHEN** an AVI, IVF, FLV or ASF file that FFmpeg wrote to a pipe is decoded
- **THEN** every frame is yielded, no error, and the decoder notes that the file states no length

## MODIFIED Requirements

### Requirement: A hole in display order near the end of a stream that states no length

The decoder SHALL note that a file states no length: an elementary stream, an MPEG transport or
program stream, or an AVI, IVF, FLV or ASF file whose writer left it out. For an H.264, HEVC or
MPEG video stream of such a file decoded to its end, it SHALL also note how many pictures a hole
in display order near the end leaves out, where its steps are even everywhere else. ADR 0217
and ADR 0222 in `docs/adr/` say why.

#### Scenario: A stream cut after a picture shown later

- **WHEN** an H.264, HEVC or MPEG-2 elementary stream with B pictures is cut after a picture
  coded ahead of two pictures shown before it
- **THEN** the decoder yields the pictures before the cut and no error, and notes that the hole
  leaves out 2 pictures

#### Scenario: A complete stream with B pictures

- **WHEN** the same streams are decoded whole
- **THEN** the decoder notes that the file states no length, and no hole

#### Scenario: A format that states its length

- **WHEN** an MP4 or Matroska file is decoded
- **THEN** the decoder notes nothing about its length

#### Scenario: A complete Ogg file, whose last page ends the stream

- **WHEN** an Ogg file is decoded
- **THEN** the decoder notes nothing about its length
