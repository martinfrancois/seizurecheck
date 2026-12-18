## ADDED Requirements

### Requirement: DV in raw DV, MOV and AVI

The decoder SHALL read DV25 in 4:2:0 from a raw DV file, from MOV and from AVI, and DVCPRO50 in
4:2:2 and DVCPRO HD at 1280 by 1080 in 4:2:2 from MOV and from AVI.

#### Scenario: The DV formats in each container

- **WHEN** a frame of DV25 PAL is decoded from a raw DV, a MOV or an AVI file, or a frame of
  DVCPRO50 or of DVCPRO HD 1080 from a MOV or an AVI file
- **THEN** the file reports its container, the codec `dvvideo`, its pixel format and its size, and
  yields its frame

## MODIFIED Requirements

### Requirement: A hole in display order near the end of a stream that states no length

The decoder SHALL note that a file states no length: an elementary stream, an MPEG transport or
program stream, a raw DV file, or an AVI, IVF, FLV or ASF file whose writer left it out. For an
H.264, HEVC or MPEG video stream of such a file decoded to its end, it SHALL also note how many
pictures a hole in display order near the end leaves out, where its steps are even everywhere
else. ADR 0217 and ADR 0222 in `docs/adr/` say why.

#### Scenario: A stream cut after a picture shown later

- **WHEN** an H.264, HEVC or MPEG-2 elementary stream with B pictures is cut after a picture
  coded ahead of two pictures shown before it
- **THEN** the decoder yields the pictures before the cut and no error, and notes that the hole
  leaves out 2 pictures

#### Scenario: A complete stream with B pictures

- **WHEN** the same streams are decoded whole
- **THEN** the decoder notes that the file states no length, and no hole

#### Scenario: A raw DV file

- **WHEN** a raw DV file is decoded
- **THEN** the decoder notes that the file states no length

#### Scenario: A format that states its length

- **WHEN** an MP4 or Matroska file is decoded
- **THEN** the decoder notes nothing about its length

#### Scenario: A complete Ogg file, whose last page ends the stream

- **WHEN** an Ogg file is decoded
- **THEN** the decoder notes nothing about its length
