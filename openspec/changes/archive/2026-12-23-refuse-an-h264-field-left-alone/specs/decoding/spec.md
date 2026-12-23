## ADDED Requirements

### Requirement: An H.264 field picture without the other field of its frame

The decoder SHALL end the decoding with a damage error at an H.264 field picture that is followed by
the end of the stream or by a picture that is not the other field of its frame. The error SHALL name the
parity and the frame number of the field and SHALL say that at least one field is missing, there or
before it. Why: `docs/adr/0560-an-h264-field-picture-without-the-other-field-of-its-frame-is-refused.md`.

#### Scenario: Whole streams

- **WHEN** an H.264 stream codes some frames as two field pictures and others as one picture, bare, in a
  transport stream or in MP4
- **THEN** every frame is yielded with the levels it was coded with

#### Scenario: A second field that is missing

- **WHEN** the bottom field of a frame is missing from such a stream, whether or not other frames depend
  on that frame
- **THEN** decoding ends with an error that names the top field left alone

#### Scenario: A first field that is missing

- **WHEN** the top field of a frame is missing from such a stream, whether or not other frames depend on
  that frame
- **THEN** decoding ends with an error that names a bottom field left alone

#### Scenario: The last field of the stream is missing

- **WHEN** the stream ends after the first field of a frame
- **THEN** decoding ends with an error that names that field

## MODIFIED Requirements

### Requirement: What FFmpeg logs about H.264 reference pictures from before the start

After an H.264 recovery point, on one thread, the decoder SHALL NOT end the decoding for FFmpeg's
messages that a reference picture from before the start is unused or discarded, or that a slice
lists a reference the decoder has no picture for. It SHALL forgive none once the encoder can hold no
picture from before the start or at a gap in the frame numbers.
Every other error SHALL end the decoding.

#### Scenario: A reference picture from before the start

- **WHEN** the H.264 stream with open groups starts at the I picture of frame 12, and the picture
  after it marks a picture from before frame 12 as unused, which FFmpeg logs as an error
- **THEN** frames 12 to 23 are yielded and no error

#### Scenario: A list of references longer than the pictures since the start

- **WHEN** an H.264 stream with open groups starts at the I picture of frame 36, whose frame number
  is so low that FFmpeg sees no gap before it, and a picture after it lists more references than
  were decoded since
- **THEN** the frames from frame 36 on are yielded and no error

#### Scenario: Field pictures from a recovery point on

- **WHEN** an H.264 stream of field pictures starts at a recovery point, and its first pictures list
  more references than were decoded since
- **THEN** every frame is yielded with the levels it was coded with, and the notes count no leading
  picture

#### Scenario: A field lost after the start

- **WHEN** the top or the bottom field of a later frame is missing from such a stream, and FFmpeg logs
  that a later reference list lacks a picture
- **THEN** decoding ends with an error that names the field left alone
