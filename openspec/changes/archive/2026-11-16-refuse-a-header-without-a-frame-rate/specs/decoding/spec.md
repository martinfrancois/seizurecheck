## MODIFIED Requirements

### Requirement: The frame rate of an elementary stream

An H.264, HEVC or AV1 elementary stream SHALL have the rate its timing information states, and an
MPEG-4 Part 2 one the fixed rate of its video object layer header or none. The grid of the frame
slots of such a stream whose headers state a rate SHALL be that rate, and of every other stream
FFmpeg's `r_frame_rate`. Why:
`docs/adr/0208-an-elementary-stream-has-the-frame-rate-its-headers-state.md` and
`docs/adr/0216-every-header-of-an-elementary-stream-states-its-frame-rate.md`.

#### Scenario: An H.264 stream of 30 frames per second

- **WHEN** an H.264 elementary stream whose timing information states 30 frames per second is
  opened
- **THEN** its frame rate is 30, and its frames are 1/30 s apart

#### Scenario: An AV1 stream of 30 frames per second

- **WHEN** an AV1 stream in the low overhead bitstream format whose sequence header states 30
  frames per second is opened
- **THEN** its frame rate is 30, and its frames are 1/30 s apart

#### Scenario: An MPEG-4 Part 2 stream with and without a fixed rate

- **WHEN** an MPEG-4 Part 2 elementary stream whose video object layer header states a time
  resolution of 30,000 and a fixed picture duration of 1001 ticks is opened, and one without a
  fixed duration
- **THEN** the first has the frame rate 30,000/1,001 and the second none

## REMOVED Requirements

### Requirement: An H.264 or HEVC elementary stream without a frame rate

**Reason**: AV1 joins it, and a header further on counts too.
**Migration**: The requirement "An elementary stream with a header that states no frame rate".

## ADDED Requirements

### Requirement: An elementary stream with a header that states no frame rate

The decoder SHALL refuse an H.264, HEVC or AV1 elementary stream once a header that FFmpeg's
parser takes frame times from states no frame rate, with a message that says how to put the
stream in a container at its rate. Why:
`docs/adr/0216-every-header-of-an-elementary-stream-states-its-frame-rate.md`.

#### Scenario: Streams without a rate

- **WHEN** an HEVC elementary stream without timing information or an AV1 stream whose sequence
  header has none is opened
- **THEN** the decoder refuses it and names a way to put it in a container at its rate

#### Scenario: A rate after none

- **WHEN** an HEVC elementary stream whose first parameter sets state no rate and whose later ones
  state 50 frames per second is decoded
- **THEN** the decoder refuses it and names a way to put it in a container at its rate

#### Scenario: No rate after one

- **WHEN** an HEVC elementary stream whose first parameter sets state 50 frames per second and
  whose later ones state no rate is decoded
- **THEN** the decoder hands out the frames it decoded before the later sets and then refuses the
  stream
