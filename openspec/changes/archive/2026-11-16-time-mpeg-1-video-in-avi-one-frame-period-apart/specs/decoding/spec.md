## ADDED Requirements

### Requirement: The frame times of MPEG-1 video in an AVI file

The decoder SHALL give the frames of MPEG-1 video in an AVI file no stored time: the first starts
at 0 and each next one a period of the rate of the first sequence header seizurecheck reads after the
one before, and every frame is counted as estimated. A packet whose decoding time is missing or
not one period after the one before SHALL end the decoding unread. Settled in
`docs/adr/0213-mpeg-1-video-in-an-avi-file-shows-each-frame-one-frame-period-after-the-one-before.md`.

#### Scenario: MPEG-1 video in AVI with B pictures

- **WHEN** an AVI file of 9 frames of MPEG-1 video at 25 frames per second with B pictures and a
  time base of 1/25 s is decoded
- **THEN** the frames are one tick apart, starting at 0, the last ends at tick 9, and 9 estimated
  timestamps are counted

#### Scenario: MPEG-1 video in AVI without B pictures

- **WHEN** an AVI file of 9 frames of MPEG-1 video without B pictures at 25 frames per second is
  decoded
- **THEN** the frames are one tick apart, starting at 0

#### Scenario: MPEG-1 video in AVI that starts with an open group

- **WHEN** an AVI file of MPEG-1 video at 25 frames per second whose first group is open, with a
  time base of 1/600 s, is decoded
- **THEN** FFmpeg leaves out the B picture that predicts from before the stream, and the 5 frames
  left are 24 ticks apart, starting at 0

#### Scenario: MPEG-1 video copied into AVI from a program stream

- **WHEN** an AVI file of 9 frames at 25 frames per second that the ffmpeg program copied from a
  program stream, with a time base of 1/600 s, is decoded
- **THEN** the frames are 24 ticks apart, starting at 0

#### Scenario: MPEG-1 video in AVI whose decoding times step by another length

- **WHEN** an AVI file of MPEG-1 video is decoded whose seventh chunk is empty, or whose period
  of 1,001/24,000 s is no whole number of its ticks of 1/600 s, or which steps by 1/30 s while
  its sequence header states 25 frames per second
- **THEN** the decoding ends with an error that seizurecheck does not read the layout of the video,
  and there is no verdict

### Requirement: The index of an AVI file with MPEG-1 video

Where an AVI file with MPEG-1 video has an index, a packet that is not the next entry of the
index as FFmpeg read it before it read a packet, at the same decoding time and chunk, and an
index with entries left after the last packet, SHALL end the decoding unread, because FFmpeg
reads the stored chunks and other readers go by the index.
Settled in
`docs/adr/0213-mpeg-1-video-in-an-avi-file-shows-each-frame-one-frame-period-after-the-one-before.md`.

#### Scenario: MPEG-1 video in AVI whose index leaves a chunk out

- **WHEN** an AVI file of MPEG-1 video is decoded whose index lists its fifth chunk as one of a
  stream the file does not have
- **THEN** the decoding ends at that chunk with an error that seizurecheck does not read the layout
  of the video

#### Scenario: MPEG-1 video in AVI whose index lists a chunk twice

- **WHEN** an AVI file of MPEG-1 video is decoded whose last index entry gives the seventh chunk
- **THEN** the decoding ends at the last chunk with an error that seizurecheck does not read the
  layout of the video

#### Scenario: MPEG-1 video in AVI whose index lists a chunk it does not store

- **WHEN** an AVI file of MPEG-1 video is decoded whose last stored chunk is tagged as junk while
  its index lists it
- **THEN** the decoding ends after the last chunk FFmpeg reads with an error that seizurecheck does
  not read the layout of the video

#### Scenario: MPEG-1 video in AVI without an index

- **WHEN** an AVI file of 9 frames of MPEG-1 video at 25 frames per second without an index is
  decoded
- **THEN** the frames are one tick apart, starting at 0
