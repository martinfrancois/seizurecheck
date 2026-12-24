## ADDED Requirements

### Requirement: Every picture of an H.264 stream in the order it is shown in

The decoder SHALL hold back as many pictures of an H.264 stream as its level allows, up to 15, where the
stream does not state how many are out of order. It SHALL end the decoding, as for a layout it does not read,
when FFmpeg drops a picture that comes after one shown later, or returns it after 16 such pictures. Why:
`docs/adr/0610-an-h264-stream-of-which-ffmpeg-drops-a-picture-gets-no-verdict.md`.

#### Scenario: A stream that states no number

- **WHEN** an H.264 stream of 13 pictures needs one picture held back at first and two later on, and does not
  state how many are out of order
- **THEN** all 13 frames are yielded in the order they are shown in

#### Scenario: A stream that states the right number

- **WHEN** the same stream states that at most two pictures are out of order
- **THEN** all 13 frames are yielded in the order they are shown in

#### Scenario: A stream that states too small a number

- **WHEN** the same stream states that at most one picture is out of order
- **THEN** decoding ends with an error that says that FFmpeg drops a picture or shows it later

#### Scenario: A picture that comes far too late

- **WHEN** a picture of a stream that does not state how many are out of order comes after 15 pictures that
  are shown later, and in another stream after 16
- **THEN** all frames of the first stream are yielded in the order they are shown in, and decoding of the
  second ends with the same error

#### Scenario: A stream that needs pictures held back after one that needs none

- **WHEN** a stream that states that no picture is out of order goes on with the stream of 13 pictures, which
  states two or no number
- **THEN** decoding ends with the same error

### Requirement: H.264 frame numbers that skip the number they start again from

The decoder SHALL end the decoding, as for a layout it does not read, at a picture of an H.264 stream whose
order counts have type 1 or 2 that has a lower frame number than the picture before it, is no IDR picture and
does not have the number 0. Why:
`docs/adr/0610-an-h264-stream-of-which-ffmpeg-drops-a-picture-gets-no-verdict.md`.

#### Scenario: Skipped numbers that pass 0

- **WHEN** the frame numbers of a stream with order counts of type 2 are 0, 2, 4 and so on up to 14, and then 0
  and 2
- **THEN** every frame is yielded in the order it is shown in

#### Scenario: Skipped numbers that leave 0 out

- **WHEN** the frame numbers of such a stream are 0, 3, 6 and so on up to 15, and then 2 and 5
- **THEN** decoding ends with an error that says that the stream skips the frame number 0

### Requirement: An H.264 order count that starts again without an IDR picture

The decoder SHALL end the decoding, as for a layout it does not read, where a picture that is no IDR picture
starts the H.264 order count again and states a lower count than a picture before it, is the second field of a
frame with a count of type 0 or has one of type 1, or where FFmpeg counts the pictures after it by different
turns. It SHALL do so at a slice header it cannot read far enough. Why:
`docs/adr/0610-an-h264-stream-of-which-ffmpeg-drops-a-picture-gets-no-verdict.md`.

#### Scenario: A higher count

- **WHEN** the first or the second picture of an H.264 stream marks every earlier picture as unused for
  reference and states the highest order count so far
- **THEN** every frame is yielded in the order it is shown in

#### Scenario: A lower count

- **WHEN** the third picture of a stream marks every earlier picture as unused for reference and states a
  lower order count than the second
- **THEN** decoding ends with an error that says that the order of the pictures starts again

#### Scenario: Two restarts

- **WHEN** two reference pictures mark every earlier picture as unused for reference, with a picture that is no
  reference picture after each, and each states the highest order count so far
- **THEN** every frame is yielded in the order it is shown in

#### Scenario: Order counts of type 1

- **WHEN** a picture of a stream whose order counts have type 1 marks every earlier picture as unused for
  reference
- **THEN** decoding ends with the same error

#### Scenario: A second field

- **WHEN** the third frame of a stream is two field pictures, of which the second marks every earlier picture as
  unused for reference
- **THEN** decoding ends with the same error

#### Scenario: A slice header that cannot be read

- **WHEN** the memory management operations of a reference picture hold one that does not exist
- **THEN** decoding ends with an error that says that a slice header cannot be read

#### Scenario: Pictures half a turn away

- **WHEN** the fourth picture of a stream does so with the order count 130 of 256, and the next two
  pictures, of which the first is no reference picture, have the counts 2 and 4
- **THEN** decoding ends with the same error

## MODIFIED Requirements

### Requirement: An H.264 field picture without the other field of its frame

The decoder SHALL end the decoding with a damage error at an H.264 field picture that is followed by
the end of the stream or by a picture that is not the other field of its frame. The error SHALL name the
parity and the frame number of the field and SHALL say that at least one field is missing, there or
before it. Why: `docs/adr/0560-an-h264-field-picture-without-the-other-field-of-its-frame-is-refused.md`.

#### Scenario: Whole streams

- **WHEN** an H.264 stream codes some frames as two field pictures and others as one picture, bare, in a
  transport stream or in MP4
- **THEN** every frame is yielded with the levels it was coded with

#### Scenario: A second field that is missing

- **WHEN** the bottom field of a frame is missing from such a stream, whether or not other frames depend
  on that frame
- **THEN** decoding ends with an error that names the top field left alone

#### Scenario: A first field that is missing

- **WHEN** the top field of a frame is missing from such a stream, whether or not other frames depend on
  that frame
- **THEN** decoding ends with an error that names a bottom field left alone

#### Scenario: The last field of the stream is missing

- **WHEN** the stream ends after the first field of a frame
- **THEN** decoding ends with an error that names that field

#### Scenario: A first field that starts the order count again

- **WHEN** the first field of a frame marks every earlier picture as unused for reference, and the second field has
  the frame number 0
- **THEN** every frame is yielded with the levels it was coded with

#### Scenario: A second field that keeps its number

- **WHEN** the first field of the frame with the number 2 marks every earlier picture as unused for reference, and
  the second field has the number 2 and not 0
- **THEN** decoding ends with an error that names the top field with the frame number 2

#### Scenario: Two lost fields around the number 0

- **WHEN** a stream lost the bottom field of the frame with the number 15 and the top field of the frame after
  it, which has the number 0
- **THEN** decoding ends with an error that names the top field with the frame number 15
