## ADDED Requirements

### Requirement: Frame times of MPEG-2 video in ASF

Where the ASF count finds one increasing time per MPEG-2 picture, each a whole frame, the decoder SHALL
use those times in order for the frames it shows. A media object without a picture SHALL take no time,
and each object SHALL give only one. Where the steps between the times differ by more than 1 ms, the
decoder SHALL do so only if the video starts with an I picture after a sequence header and holds no B
picture. Otherwise it SHALL keep FFmpeg's times.

#### Scenario: A complete video at 25 frames per second

- **WHEN** an ASF file holds 50 MPEG-2 pictures at 0, 40, 80 ms and so on to 1,960 ms,
  including when objects span packets or an object of zero stuffing comes first
- **THEN** the first frame lasts 40 ms, each following frame lasts 40 ms, the last ends at
  2,000 ms and no slot is empty

#### Scenario: A picture missing within the video

- **WHEN** the file holds the pictures at 0, 40, 80, 120, 160, 240, 280 and 320 ms
- **THEN** only the slot at 200 ms is empty

#### Scenario: B pictures shown before a reference picture

- **WHEN** nine MPEG-2 pictures with B pictures have increasing object times from 0 to
  320 ms in steps of 40 ms
- **THEN** the frames in display order start at 0, 40, 80, 120, 160, 200, 240, 280 and 320 ms

#### Scenario: The fields of a frame stored as two pictures

- **WHEN** the file holds 20 field pictures 20 ms apart, which FFmpeg joins into 10 frames
- **THEN** the frames keep FFmpeg's times

#### Scenario: A cut that starts in an open group

- **WHEN** the file holds 12 pictures from 240 ms on, 40 ms apart, and the decoder leaves out the two B
  pictures after the first
- **THEN** the 10 frames start at 240, 280, 320 ms and so on, and no slot is empty

#### Scenario: A cut with uneven times

- **WHEN** the file holds 12 pictures at 0, 1, 2, 20, 60 ms and so on, and the decoder leaves out the
  two B pictures after the first
- **THEN** the frames start at 0, 60, 100, 140 ms and so on, as FFmpeg times them, and decoding ends
  with an error at the last frame, for which FFmpeg gives no time
