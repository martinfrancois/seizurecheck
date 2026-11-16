## ADDED Requirements

### Requirement: The frame rate of an elementary stream

An H.264 or HEVC elementary stream SHALL have the frame rate its timing information states, and
an MPEG-4 Part 2 elementary stream the fixed rate of its video object layer header, or no rate
when the header states none. The grid of the frame slots of such an elementary stream whose
headers state a rate SHALL be that rate, and of every other stream FFmpeg's `r_frame_rate`. Why:
`docs/adr/0208-an-elementary-stream-has-the-frame-rate-its-headers-state.md`.

#### Scenario: An H.264 stream of 30 frames per second

- **WHEN** an H.264 elementary stream whose timing information states 30 frames per second is
  opened
- **THEN** its frame rate is 30, and its frames are 1/30 s apart

#### Scenario: An MPEG-4 Part 2 stream with and without a fixed rate

- **WHEN** an MPEG-4 Part 2 elementary stream whose video object layer header states a time
  resolution of 30,000 and a fixed picture duration of 1001 ticks is opened, and one without a
  fixed duration
- **THEN** the first has the frame rate 30,000/1,001 and the second none

### Requirement: An H.264 or HEVC elementary stream without a frame rate

The decoder SHALL refuse an H.264 or HEVC elementary stream whose headers state no frame rate,
with a message that says how to put it in a container at its rate. Why:
`docs/adr/0208-an-elementary-stream-has-the-frame-rate-its-headers-state.md`.

#### Scenario: An HEVC stream without a rate

- **WHEN** an HEVC elementary stream without timing information is opened
- **THEN** the decoder refuses it and names a way to put it in a container at its rate

## MODIFIED Requirements

### Requirement: The slots of the frame rate that hold no frame

When every frame time of a video file lies on the grid of the stream's frame rate, more than half
of the steps between frames are one frame duration, and some step spans more, the decoder SHALL
report how many slots of that grid hold no frame and where the first and the last start. Why:
`docs/adr/0206-frame-slots-that-hold-no-frame-are-named-in-the-report.md`.

#### Scenario: One frame missing from a constant rate

- **WHEN** the decoder reads a Matroska file of 25 frames per second without its frame at 200 ms
- **THEN** it reports one slot that holds no frame, at 200 ms

#### Scenario: Times rounded to a tick of the stream

- **WHEN** the decoder reads a stream of 30,000/1,001 frames per second whose times are stored in
  whole milliseconds, without one frame
- **THEN** it reports one slot that holds no frame

#### Scenario: Three single steps of five

- **WHEN** the decoder reads frames at 0, 40, 120, 160, 240 and 280 ms of a stream of 25 frames
  per second
- **THEN** it reports two slots that hold no frame, the first at 80 ms and the last at 200 ms

#### Scenario: Variable frame times

- **WHEN** the decoder reads frames at 0, 40, 120, 160 and 400 ms of a stream of 25 frames per
  second
- **THEN** it reports no slot
