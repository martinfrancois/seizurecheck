## ADDED Requirements

### Requirement: A sequence end code FFmpeg reads past, and a sequence header that changes

The decoder SHALL refuse an MPEG-1 or MPEG-2 video file, saying why, where FFmpeg may decode it
to other pictures than it holds: a code it reads past, a sequence that changes, a cut between
packets, more than one frame in a packet, a picture in the decoder configuration, or the mark
of an encoder FFmpeg works around. Why:
`docs/adr/0185-every-mpeg-sequence-end-code-is-checked-and-a-sequence-header-keeps-its-values.md`.

#### Scenario: A code after user data before a new sequence

- **WHEN** user data or a sequence error code ends a picture, then the code, then an MPEG-1
  sequence follows an MPEG-2 one
- **THEN** decoding ends with an error that says FFmpeg reads past such a code

#### Scenario: A code at the start of a Matroska packet or alone in one

- **WHEN** a Matroska file stores the code at the start of the packet of the next sequence, or
  as a packet of its own
- **THEN** decoding ends with an error that says FFmpeg reads past such a code

#### Scenario: A code FFmpeg reads past at the end of the stream

- **WHEN** an MPEG-2 stream ends in user data and the code
- **THEN** its frames are yielded with the pixels and times of the stream without them

#### Scenario: A picture or a start code cut between two packets

- **WHEN** a packet after the first does not start with a start code, or holds a slice or an
  extension of a picture before its first picture header, or a packet ends right after a
  sequence header or in a start code prefix
- **THEN** decoding ends with an error that says FFmpeg reads each packet on its own and misses
  what is cut

#### Scenario: A decoder configuration with a picture

- **WHEN** the decoder configuration a container stores holds a picture after its sequence header
- **THEN** decoding ends with an error that says a picture in it would be a frame the stream does
  not hold

#### Scenario: More than one frame in a packet

- **WHEN** a Matroska packet holds a picture header after a frame picture, or two field
  pictures that are not a top and a bottom field
- **THEN** decoding ends with an error that says FFmpeg decodes the first and may drop the rest

#### Scenario: The mark of the TMPGEnc encoder

- **WHEN** user data in a packet or in the decoder configuration holds `\0TMPGEXS\0`
- **THEN** decoding ends with an error that says FFmpeg decodes every picture with a workaround
  for that encoder

#### Scenario: A decoder configuration with another sequence

- **WHEN** a Matroska track of an MPEG-1 stream stores an MPEG-2 sequence header and sequence
  extension as its decoder configuration
- **THEN** decoding ends with an error that says FFmpeg reads the header as a repeat

#### Scenario: A sequence header with other values and no code

- **WHEN** an MPEG-1 sequence follows an MPEG-2 one, or a sequence that sets `low_delay` follows
  one that does not, or the size, chroma format or colour description changes, with no code
  between them
- **THEN** decoding ends with an error that says FFmpeg reads the header as a repeat

#### Scenario: Other quantiser matrices

- **WHEN** a repeated sequence header loads other quantiser matrices
- **THEN** every frame is yielded
