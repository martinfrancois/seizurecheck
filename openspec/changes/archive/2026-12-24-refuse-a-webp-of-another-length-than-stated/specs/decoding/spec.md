# decoding Specification Delta

## ADDED Requirements

### Requirement: An animated WebP of another length than its header states

The decoder SHALL end with a damage error where an animated WebP is shorter than its RIFF header states, or where
a frame of it ends after the stated end. Other data after that end SHALL NOT count as damage where FFmpeg passes
over it. Where the header states a length of 0, the decoder SHALL note that the file states no length. The record
is ADR 0615.

#### Scenario: A file cut between two frames

- **WHEN** an animated WebP of 20 frames and 1,104 bytes is cut after its second frame, at byte 150
- **THEN** 2 frames are yielded, and then a damage error that names both lengths

#### Scenario: Frames after the stated end

- **WHEN** the header of the whole file states 150 bytes
- **THEN** decoding ends with a damage error that names the stated length and the byte where a later frame ends

#### Scenario: Text after the stated end

- **WHEN** a line of text follows the whole file
- **THEN** 20 frames are yielded and no error

#### Scenario: Bytes after the stated end that FFmpeg refuses

- **WHEN** 16 bytes of the value 255 follow the whole file
- **THEN** 20 frames are yielded, and then a damage error

#### Scenario: A file without a stated length

- **WHEN** an animated WebP that the encoder `libwebp` of FFmpeg wrote to a pipe is decoded
- **THEN** every frame is yielded, no error, and the decoder notes that the file states no length

## MODIFIED Requirements

### Requirement: A hole in display order near the end of a stream that states no length

The decoder SHALL note that a file states no length: an elementary stream, an MPEG transport or
program stream, a raw DV file, or an AVI, IVF, FLV, ASF or animated WebP file whose writer left it out. For an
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
