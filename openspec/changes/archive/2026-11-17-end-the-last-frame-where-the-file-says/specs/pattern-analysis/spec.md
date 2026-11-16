## MODIFIED Requirements

### Requirement: A pattern counts once it has been on screen for half a second

A pattern pixel SHALL count once the frame that shows it ends 0.5 s or more after the first frame
that showed it there, on exact timestamps. A frame SHALL end where the next one begins, and the
last frame where the file says it ends, or after the time between the last two frames where the
file says nothing. After a frame past a time range's margin stopped the analysis, the last frame
read SHALL end at the end of the margin after the range. ADR 0214 records this. An absence
shorter than 0.5 s SHALL keep the pixel's first frame and make it a flashing pattern.

#### Scenario: One frame short of half a second at each frame rate

- **WHEN** stripes over 50.4% of the frame are shown for 11 frames at 24 frames per second, 12 at
  25, 14 at 30,000/1,001, 24 at 50 or 29 at 60, then black
- **THEN** the video passes, with the warning for a short pattern under ITU-R BT.1702-3, Ofcom
  and the NHK/JBA guideline

#### Scenario: The first frame at or over half a second

- **WHEN** the same stripes are shown for 12 frames at 24 frames per second, 13 at 25, 15 at
  30,000/1,001, 25 at 50 or 30 at 60
- **THEN** the video fails under ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline,
  with no warning

#### Scenario: A last frame held until half a second

- **WHEN** stripes over 50.4% of the frame are shown in two frames at 0 and 33 ms, and the video
  states that its last frame ends at 500 ms
- **THEN** the video fails under ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline
- **AND** with the end at 499 ms, or with no end stated, it passes, with the warning for a short
  pattern under ITU-R BT.1702-3, Ofcom and the NHK/JBA guideline

#### Scenario: The last frame read after a time range

- **WHEN** stripes over 50.4% of the frame are shown at 0 and 33 ms and black at 2 s, and the
  analysis reads the range from 0 to 100 ms with no margin before and 400 ms after
- **THEN** the stripes last until 500 ms, the end of the margin, and the video fails under
  ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline
- **AND** with a margin after of 399 ms it passes

#### Scenario: The last frame of an animated image held for half a second

- **WHEN** an animated PNG shows black for 2.2 s, then stripes over the whole frame for 1/2 s,
  played as a loop
- **THEN** it fails under ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline
- **AND** with the stripes held for 49/100 s it passes: the stripes the loop ends with last their
  own 0.49 s, not the 2.2 s since the frame before
