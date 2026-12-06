## ADDED Requirements

### Requirement: The frame rate of an MPEG elementary stream

The decoder SHALL report the frame rate of an MPEG-1 or MPEG-2 elementary stream as the
`frame_rate_code` of the first sequence header FFmpeg finds when it opens the stream states it,
in place of the 25 frames per second
FFmpeg states for every elementary stream: ISO/IEC 11172-2 clause 2.4.3.2, numbered as in its
Draft International Standard, and ISO/IEC 13818-2 table 6-4, numbered as decoders cite it, as no
edition of either text was at hand.

#### Scenario: An MPEG-1 elementary stream at 24,000/1,001 frames per second

- **WHEN** an MPEG-1 elementary stream whose sequence header states 24,000/1,001 frames per
  second is opened
- **THEN** the frame rate is reported as 24,000/1,001

#### Scenario: An MPEG-2 elementary stream at 24,000/1,001 frames per second

- **WHEN** an MPEG-2 elementary stream whose sequence header states 24,000/1,001 frames per
  second is opened
- **THEN** the frame rate is reported as 24,000/1,001

#### Scenario: A cut stream without a sequence header where FFmpeg looks

- **WHEN** an MPEG-1 elementary stream at 30 frames per second is opened whose first sequence
  header FFmpeg does not find when it opens the stream
- **THEN** the frame rate is reported as FFmpeg's 25

### Requirement: The frame times of an MPEG-1 elementary stream

The decoder SHALL give the frames of an MPEG-1 elementary stream no stored time: the first starts
at 0 and each next one a period of the rate of the first sequence header seizurecheck reads after the
one before, and every frame is counted as estimated. MPEG-2 elementary streams and MPEG-1 video in a container that
stores times SHALL keep FFmpeg's times. This is an interpretation, settled in
`docs/adr/0203-an-mpeg-1-elementary-stream-shows-each-frame-one-frame-period-after-the-one-before.md`.

#### Scenario: An MPEG-1 elementary stream with B pictures

- **WHEN** an MPEG-1 elementary stream of 9 frames at 25 frames per second with B pictures is
  decoded
- **THEN** the frames are 1/25 s apart, starting at 0, the last ends at 0.36 s, and 9 estimated
  timestamps are counted

#### Scenario: An MPEG-1 elementary stream that starts with an open group

- **WHEN** an MPEG-1 elementary stream at 25 frames per second whose first group is open is
  decoded
- **THEN** FFmpeg leaves out the B picture that predicts from before the stream, and the 5 frames
  left are 1/25 s apart, starting at 0

#### Scenario: An MPEG-1 elementary stream at 24,000/1,001 frames per second with B pictures

- **WHEN** an MPEG-1 elementary stream of 9 frames at 24,000/1,001 frames per second with B
  pictures is decoded
- **THEN** every frame is decoded, 1,001/24,000 s after the one before

#### Scenario: A cut MPEG-1 elementary stream without a sequence header where FFmpeg looks

- **WHEN** an MPEG-1 elementary stream at 30 frames per second is decoded whose first sequence
  header FFmpeg does not find when it opens the stream
- **THEN** the frames are 1/30 s apart, the rate of the sequence header seizurecheck reads first

#### Scenario: MPEG-1 video in a program stream

- **WHEN** a program stream with MPEG-1 video is decoded
- **THEN** the frames keep the times the program stream stores
