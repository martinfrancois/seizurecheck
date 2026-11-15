## ADDED Requirements

### Requirement: The frame after a placed repeat takes its decoding time too

When the frame before was placed one frame on because it stores the same timestamp as the frame
before it, the decoder SHALL place a frame that stores that place or an earlier time one frame
after it, if its decoding time is exactly there. The stored time after these two frames SHALL be
one frame later, or decoding SHALL end with an error. A third frame in a row SHALL NOT be placed.
Interpretation:
`docs/adr/0168-the-frame-after-a-placed-repeated-time-may-take-its-decoding-time-too.md`.

#### Scenario: A frame after a placed repeat that stores the repeat's place

- **WHEN** an MP4 file at 25 frames per second in ticks of 1/90,000 s stores 0, 3,600 and 7,200
  for its first frames, then 7,200 again with a decoding time of 7,201, then 10,800 with a
  decoding time of 14,400, then 18,000
- **THEN** the repeat has the time 10,800 and the frame after it the time 14,400

#### Scenario: A frame after a placed repeat with a decoding time one tick past one frame later

- **WHEN** the frame after the repeat has a decoding time of 14,401 instead
- **THEN** decoding ends at that frame with an error that gives the times 10,800 and 10,800

#### Scenario: A frame after a placed repeat with a decoding time one tick short of one frame later

- **WHEN** the frame after the repeat has a decoding time of 14,399 instead
- **THEN** decoding ends at that frame with the same error

#### Scenario: A frame after a placed repeat that stores one tick after the repeat's place

- **WHEN** the frame after the repeat stores 10,801 instead, with the same decoding time
- **THEN** decoding ends at that frame with an error that gives the times 10,800 and 10,801

#### Scenario: A third frame in a row

- **WHEN** the frame after the two placed frames stores 14,400, with a decoding time of 18,000
- **THEN** decoding ends at that frame with an error that gives the times 14,400 and 14,400

#### Scenario: A frame after a placed step back

- **WHEN** after the same first three frames a frame stores 0, with a decoding time of 10,800, and
  the frame after it stores 10,800, with a decoding time of 14,400
- **THEN** decoding ends at the frame after it with an error that gives the times 10,800 and
  10,800

## MODIFIED Requirements

### Requirement: A frame time that does not rise takes its decoding time one frame on

When a stored timestamp does not rise and the stated frame rate has a whole number of ticks per
frame, the decoder SHALL place the frame one frame after the frame before if its decoding time is
there, or, when both frames store the same timestamp, between the two. Except after a placed
repeat, the next stored time SHALL be one frame later, or decoding SHALL end with an error.
Interpretation:
`docs/adr/0168-the-frame-after-a-placed-repeated-time-may-take-its-decoding-time-too.md`.

#### Scenario: A time that steps back after a key frame

- **WHEN** an MP4 file at 25 frames per second in ticks of 1/90,000 s stores 0, 3,600 and 7,200
  for its first frames, then 0 for a frame whose decoding time is 10,800, then 14,400
- **THEN** that frame has the time 10,800

#### Scenario: A repeated time with a decoding time one tick later

- **WHEN** after the same first three frames a frame stores 7,200 again, with a decoding time of
  7,201, and the frame after it stores 14,400
- **THEN** that frame has the time 10,800

#### Scenario: A decoding time one tick short of one frame later

- **WHEN** that frame's decoding time is 10,799 instead
- **THEN** that frame has the time 10,800

#### Scenario: A repeated time with the decoding time of the frame before

- **WHEN** that frame's decoding time is 7,200 instead
- **THEN** decoding ends at that frame with an error that gives the times 7,200 and 7,200 and says
  when the frame is shown is unclear

#### Scenario: A decoding time one tick past one frame later

- **WHEN** that frame's decoding time is 10,801 instead
- **THEN** decoding ends at that frame with the same error

#### Scenario: A repeat of a time the frame before does not store

- **WHEN** after the frames at 0 and 3,600 a frame has no timestamp of its own and gets 7,200 from
  FFmpeg, and the next frame stores 7,200 with a decoding time of 7,201
- **THEN** decoding ends at that frame with an error that gives the times 7,200 and 7,200

#### Scenario: A time that steps back with a decoding time one tick short of one frame later

- **WHEN** after the same first three frames a frame stores 3,600, with a decoding time of 10,799
- **THEN** decoding ends at that frame with an error that gives the times 7,200 and 3,600

#### Scenario: The frame after a placed one

- **WHEN** the frame after a frame placed at 10,800 stores 14,401
- **THEN** decoding ends at that frame with an error that gives the times 10,800 and 14,401

#### Scenario: The frame after a placed one has no timestamp

- **WHEN** the frame after a frame placed at 10,800 has no timestamp of its own
- **THEN** decoding ends at that frame with an error that gives the time 10,800 and says the frame
  has no timestamp to confirm it

### Requirement: Frames placed by their decoding time are counted

The decoder SHALL count the frames it places one frame after the frame before by their decoding
times and give the times of the first and the last of them.

#### Scenario: Two placed frames

- **WHEN** an MP4 file at 25 frames per second in ticks of 1/90,000 s has two frames after key
  frames that step back, at 10,800 and 43,200 by their decoding times
- **THEN** the decoder counts 2 placed frames, between 10,800 and 43,200

#### Scenario: A step back and a repeated time

- **WHEN** an MP4 file at 25 frames per second in ticks of 1/90,000 s has a frame that steps back
  with a decoding time of 10,800, and a frame that repeats the stored time 25,200 of the frame
  before with a decoding time of 25,201, followed by a frame at 32,400
- **THEN** the decoder counts 2 placed frames, between 10,800 and 28,800

#### Scenario: A repeated time and the frame after it

- **WHEN** an MP4 file at 25 frames per second in ticks of 1/90,000 s has a frame that repeats the
  stored time 25,200 of the frame before with a decoding time of 25,201, then a frame that stores
  28,800 with a decoding time of 32,400, then a frame at 36,000
- **THEN** the decoder counts 2 placed frames, between 28,800 and 32,400

#### Scenario: No placed frame

- **WHEN** an MP4 file at 25 frames per second stores 28,800 and then 64,800
- **THEN** the decoder counts no placed frame
