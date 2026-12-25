# decoding Specification Delta

## ADDED Requirements

### Requirement: The pictures of a VVC stream that FFmpeg does not return

The notes of a VVC video SHALL give as left out at the start the pictures before the recovery point of a gradual
decoding refresh that starts the stream, and the leading pictures FFmpeg leaves out of the random access picture that
starts it. They SHALL give every other picture that FFmpeg returned no frame for as dropped, as for an HEVC video, also
one marked as not to be shown. Why:
`docs/adr/0625-the-pictures-of-a-vvc-stream-that-ffmpeg-does-not-return-are-counted.md`.

#### Scenario: A sequence that says to leave out what waits

- **WHEN** a VVC stream of 24 pictures comes twice, 5 of them wait to be shown at the join, one with the order count of
  the first picture of the second half, and that picture says not to output them
- **THEN** 44 frames are yielded, and the notes give 4 dropped pictures at 1 place, at the time of the 21st frame

#### Scenario: A clean random access picture after the end of a sequence

- **WHEN** a clean random access picture that starts a sequence inside the stream has 15 leading pictures that can be
  predicted from pictures before it
- **THEN** the notes give 15 dropped pictures at 1 place

#### Scenario: A later sequence that starts at a gradual decoding refresh picture

- **WHEN** a sequence inside a VVC stream starts at a gradual decoding refresh picture, and 2 pictures come before its
  recovery point
- **THEN** the notes give 2 dropped pictures at 1 place as soon as its first frame is yielded

#### Scenario: A stream that starts at a clean random access picture

- **WHEN** a VVC stream starts at that picture
- **THEN** 2 of its 17 pictures are yielded, and the notes give 15 leading pictures and no dropped ones

#### Scenario: A stream that starts at a gradual decoding refresh picture

- **WHEN** a VVC stream starts at a gradual decoding refresh picture whose recovery point is the 17th picture
- **THEN** 1 frame is yielded, and the notes give 16 pictures before the recovery point and no dropped ones

#### Scenario: A whole VVC stream

- **WHEN** every picture of a VVC stream comes back
- **THEN** the notes give no picture as left out or dropped

## MODIFIED Requirements

### Requirement: Pictures dropped where an HEVC sequence starts

The notes of an HEVC video SHALL give how many pictures that say they are shown FFmpeg returned no
frame for, after the first random access picture and its leading pictures, at how many starts of a
coded video sequence, and the times of the first frame after the first and after the last of these.
Pictures the edit list leaves out SHALL NOT count. The notes SHALL give none for other video, VVC aside.
Why:
`docs/adr/0484-pictures-ffmpeg-drops-where-an-hevc-sequence-starts-are-counted.md`.

#### Scenario: A broken link access picture

- **WHEN** an HEVC stream of 24 frames at 25 frames per second, bare or in a transport stream, has a
  broken link access picture at frame 12, and the three frames before it follow it in decoding order
- **THEN** 21 frames are yielded, and the notes give 3 pictures at 1 place, at the time of the frame of
  that picture

#### Scenario: A clean random access picture after the end of a sequence

- **WHEN** the same stream has a clean random access picture at frame 12 after a unit that ends a
  sequence, and frames 7 and 8 still wait to be shown when it comes
- **THEN** 19 frames are yielded, and the notes give 5 pictures at 1 place

#### Scenario: A whole stream

- **WHEN** an HEVC stream has a clean random access picture inside a sequence, or its sequences start
  with IDR pictures that let the pictures before them be shown
- **THEN** the notes give no dropped pictures

#### Scenario: An end of sequence that FFmpeg overlooks

- **WHEN** a unit that ends a sequence comes behind an access unit delimiter, in the packet of a clean
  random access picture, and pictures shown before that picture follow it
- **THEN** decoding ends with an error that says that FFmpeg returns the pictures in another order

#### Scenario: A skipped picture that is not shown

- **WHEN** the header of a leading picture that FFmpeg skips says that the picture is not output
- **THEN** it does not count

#### Scenario: A join outside the edit list

- **WHEN** the edit list of an MP4 file shows two of the three dropped pictures, or only the media from
  the join on
- **THEN** the notes give 2 pictures at the time of the last frame, or none

#### Scenario: An edit that starts inside the time of a dropped picture

- **WHEN** an edit starts after the time of a dropped picture and before the time of the next picture
- **THEN** the dropped picture counts, whatever duration its packet states
