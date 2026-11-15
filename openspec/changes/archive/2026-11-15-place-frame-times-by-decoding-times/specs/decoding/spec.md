## MODIFIED Requirements

### Requirement: Timestamps in whole ticks that rise

The decoder SHALL give each frame the timestamp the file stores, as a whole number of ticks of
one time base. A timestamp that is not higher than the one before and gets no place by its
decoding time, or that does not fit the integer type, SHALL end decoding with an error.

#### Scenario: A variable frame rate

- **WHEN** a file with a time base of 1/1,000 s stores the times 0, 40, 120, 160 and 400 ms
- **THEN** the frames have exactly those times

#### Scenario: A time that does not rise

- **WHEN** a frame of a Matroska file has the same time as the frame before it
- **THEN** decoding ends with an error that gives both times

#### Scenario: A gap

- **WHEN** an MP4 file at 25 frames per second stores 28,800 and then 64,800
- **THEN** the frames have exactly those times

## ADDED Requirements

### Requirement: A frame time that does not rise takes its decoding time one frame on

When a stored timestamp is not higher than the one before, the decoder SHALL take the frame's
decoding time from FFmpeg, if the stated frame rate has a whole number of ticks per frame and that
time is exactly one frame after the frame before. The next stored time SHALL then be one frame
later, or decoding SHALL end with an error. This is an interpretation, settled in
`docs/adr/0169-a-frame-time-that-does-not-rise-takes-its-decoding-time-one-frame-on.md`.

#### Scenario: A time that steps back after a key frame

- **WHEN** an MP4 file at 25 frames per second in ticks of 1/90,000 s stores 0, 3,600 and 7,200
  for its first frames, then 0 for a frame whose decoding time is 10,800, then 14,400
- **THEN** that frame has the time 10,800

#### Scenario: A decoding time one tick short of one frame later

- **WHEN** after the same first three frames a frame stores 7,200 again, with a decoding time of
  10,799
- **THEN** decoding ends at that frame with an error that gives the times 7,200 and 7,200 and says
  when the frame is shown is unclear

#### Scenario: A decoding time one tick past one frame later

- **WHEN** that frame's decoding time is 10,801 instead
- **THEN** decoding ends at that frame with the same error

#### Scenario: The frame after a placed one

- **WHEN** the frame after a frame placed at 10,800 stores 14,401
- **THEN** decoding ends at that frame with an error that gives the times 10,800 and 14,401

#### Scenario: The frame after a placed one has no timestamp

- **WHEN** the frame after a frame placed at 10,800 has no timestamp of its own
- **THEN** decoding ends at that frame with an error that gives the time 10,800 and says the frame
  has no timestamp to confirm it

### Requirement: Frames placed by their decoding time are counted

The decoder SHALL count the frames it gives their decoding time and give the times of the first
and the last of them.

#### Scenario: Two placed frames

- **WHEN** an MP4 file at 25 frames per second in ticks of 1/90,000 s has two frames after key
  frames that step back, at 10,800 and 43,200 by their decoding times
- **THEN** the decoder counts 2 placed frames, between 10,800 and 43,200

#### Scenario: No placed frame

- **WHEN** an MP4 file at 25 frames per second stores 28,800 and then 64,800
- **THEN** the decoder counts no placed frame
