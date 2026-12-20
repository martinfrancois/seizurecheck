## ADDED Requirements

### Requirement: The rate the codec states where the Matroska reader approximates it

Where FFmpeg's Matroska reader states the fraction with no term above 30,000 that the nanosecond
duration of one frame at the codec's rate, cut off or rounded up, reduces to, the decoder SHALL
report the codec's rate as the frame rate. Why:
`docs/adr/0446-a-rate-ffmpeg-approximated-takes-the-rate-the-codec-states.md`.

#### Scenario: H.264 and HEVC at 120,000/1,001 in Matroska

- **WHEN** a Matroska file of H.264 or HEVC whose codec states 120,000/1,001 frames per second is
  opened, which FFmpeg's reader states as 29,011/242
- **THEN** its frame rate is 120,000/1,001, and frame n has the time n × 1,001/120,000 s

#### Scenario: 60,000/1,001 in Matroska

- **WHEN** the reader states 19,001/317 or 21,998/367 for a track whose codec states
  60,000/1,001
- **THEN** the frame rate is 60,000/1,001

#### Scenario: Rates the codec's rate does not explain

- **WHEN** the codec states 25 and the reader 50, or the codec 120,000/1,001 and the reader
  29,011/121
- **THEN** the frame rate is the one FFmpeg states

#### Scenario: A codec that states no rate

- **WHEN** the reader states 29,011/242 for a track whose codec states no rate, such as ProRes
- **THEN** the frame rate is 29,011/242

### Requirement: The edit rate the codec states in MXF

Where the codec of an MXF track states the track's edit rate and FFmpeg states another rate that
is not twice the edit rate, the decoder SHALL report the edit rate as the frame rate. Why:
`docs/adr/0446-a-rate-ffmpeg-approximated-takes-the-rate-the-codec-states.md`.

#### Scenario: H.264 at 120,000/1,001 in MXF

- **WHEN** an MXF file of H.264 with the edit rate 120,000/1,001 is opened, which FFmpeg states as
  120
- **THEN** its frame rate is 120,000/1,001

#### Scenario: A track of one field per edit unit

- **WHEN** an MXF track stores one field per edit unit and FFmpeg states twice its edit rate
- **THEN** the frame rate is the one FFmpeg states

### Requirement: Video above 60 frames per second

The decoder SHALL give each frame of H.264 and HEVC in MP4 and Matroska, of ProRes in MOV and of
H.264 in MXF at 100, 120,000/1,001 and 120 frames per second its exact time, frame n at n over
the frame rate, where the frames are evenly spaced and, in Matroska, the codec's headers state
the rate.

#### Scenario: The fixtures at 100, 120,000/1,001 and 120 frames per second

- **WHEN** each of the 16 fixtures at these rates is decoded
- **THEN** it states its rate, yields every frame, and frame n has the time n over that rate

#### Scenario: Seven changes within a second at 120 frames per second

- **WHEN** a clip at 120 frames per second holds seven full-frame changes, the first six 20 frames
  apart and the seventh 119 frames after the first
- **THEN** every rule set fails at the seventh change

### Requirement: The grid of the frame slots

The grid of the frame slots of a stream SHALL be the frame rate the decoder reports where an
elementary stream's headers state it or the decoder takes the codec's rate in place of FFmpeg's,
and FFmpeg's `r_frame_rate` for every other stream. Why:
`docs/adr/0208-an-elementary-stream-has-the-frame-rate-its-headers-state.md` and
`docs/adr/0446-a-rate-ffmpeg-approximated-takes-the-rate-the-codec-states.md`.

#### Scenario: A Matroska track whose codec states 120,000/1,001

- **WHEN** the decoder takes 120,000/1,001 from the codec of a Matroska track that FFmpeg states
  as 29,011/242
- **THEN** the grid of its frame slots is 120,000/1,001 frames per second

## MODIFIED Requirements

### Requirement: The frame rate of an elementary stream

An H.264, HEVC or AV1 elementary stream SHALL have the rate its timing information states, and an
MPEG-4 Part 2 one the fixed rate of its video object layer header or none. Why:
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
