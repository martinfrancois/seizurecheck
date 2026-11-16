## ADDED Requirements

### Requirement: The slots of the frame rate that hold no frame

When every frame time of a video file lies on the grid of the frame rate FFmpeg gives the stream,
more than half of the steps between frames are one frame duration, and some step spans more, the
decoder SHALL report how many slots of that grid hold no frame and where the first and the last
start. Why: `docs/adr/0206-frame-slots-that-hold-no-frame-are-named-in-the-report.md`.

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
