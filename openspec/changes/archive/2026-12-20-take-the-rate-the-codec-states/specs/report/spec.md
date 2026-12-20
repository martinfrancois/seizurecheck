## MODIFIED Requirements

### Requirement: The frame rate the report states

The frame rate in `video` SHALL be the rate of the grid of the stream's frame slots when every
frame sits on that grid, else the rate the file states when every frame sits on that grid, else
null. A frame lost from the grid SHALL keep the rate. A step over an MP4 edit boundary that is no
whole number of frame durations SHALL leave the frames with no rate. An animated image SHALL have
no frame rate.

#### Scenario: Frames off every stated grid

- **WHEN** a user checks an H.264 file in Matroska whose frames are at 0, 40, 120, 160 and 400 ms
- **THEN** `video.frame_rate` is null and `video.frames` is 5

#### Scenario: Frames on every other slot of FFmpeg's rate

- **WHEN** a user checks an MPEG-1 elementary stream at 25 frames per second, for which FFmpeg
  gives an `r_frame_rate` of 50
- **THEN** `video.frame_rate` is 25/1

#### Scenario: A frame missing from a constant rate

- **WHEN** a user checks a file of 25 frames per second that lacks its frame at 200 ms
- **THEN** `video.frame_rate` is 25/1 and `video.empty_frame_slots.count` is 1

#### Scenario: A rate FFmpeg's Matroska reader approximates

- **WHEN** a user checks H.264 at 120,000/1,001 frames per second in Matroska, which FFmpeg's
  reader states as 29,011/242
- **THEN** `video.frame_rate` is 120,000/1,001
