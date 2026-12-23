## ADDED Requirements

### Requirement: JPEG 2000 with whole chroma outside MXF

In a container other than MXF, the decoder SHALL yield a JPEG 2000 picture whose three components have
one size only as what its file says they are: the JP2 header of the packet, else the one of the sample
description, else a matrix of R'G'B'. It SHALL refuse a picture that none of them describes or that
FFmpeg decoded as something else. Why:
`docs/adr/0561-jpeg-2000-with-whole-chroma-needs-a-file-that-says-what-it-is.md`.

#### Scenario: A header in each packet

- **WHEN** a MOV file holds JPEG 2000 with whole chroma whose packets start with a JP2 header, as FFmpeg
  writes it
- **THEN** the frames are Y'CbCr or R'G'B', as the header names, with the levels they were coded with

#### Scenario: A header in the sample description

- **WHEN** a Motion JPEG 2000 file of GStreamer has its only JP2 header in the sample description
- **THEN** the frames are Y'CbCr or R'G'B', as the header names, with the levels they were coded with

#### Scenario: No header

- **WHEN** a MOV, Matroska or AVI file holds bare code streams with whole chroma and states no matrix
- **THEN** decoding ends with an error that says seizurecheck cannot tell the colours, and no frame is
  yielded

#### Scenario: The matrix of R'G'B'

- **WHEN** a Matroska file states the matrix of R'G'B' beside bare code streams
- **THEN** the frames are R'G'B'

#### Scenario: Another header partway

- **WHEN** the first packets name R'G'B' and a later one names Y'CbCr
- **THEN** decoding ends with an error at the first packet that names Y'CbCr

#### Scenario: A matrix against the header

- **WHEN** the JP2 header of a packet names R'G'B' and the file states a matrix of Y'CbCr
- **THEN** decoding ends with an error that says seizurecheck cannot tell the colours

### Requirement: JPEG 2000 headers that FFmpeg does not apply

In a container other than MXF, the decoder SHALL refuse a JPEG 2000 picture that goes by a JP2 header
which FFmpeg can apply wrongly: one that gives the channels another order or kind, one with a palette,
or one of several headers for a track. In every container it SHALL refuse a picture that FFmpeg decoded
with a palette. Why: `docs/adr/0561-jpeg-2000-with-whole-chroma-needs-a-file-that-says-what-it-is.md`.

#### Scenario: Two sample descriptions

- **WHEN** a Motion JPEG 2000 track has two sample descriptions and its packets have no header
- **THEN** decoding ends with an error that says seizurecheck cannot tell the colours, and no frame is
  yielded

#### Scenario: A palette

- **WHEN** the JP2 header of a packet or a track holds a palette
- **THEN** decoding ends with an error that says seizurecheck cannot tell the colours

#### Scenario: Another order of the channels

- **WHEN** a JP2 header of a packet or a track says that the first channel is blue or opacity
- **THEN** decoding ends with an error that says seizurecheck cannot tell the colours
