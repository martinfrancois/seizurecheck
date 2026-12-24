# Decoding

## MODIFIED Requirements

### Requirement: A frame number an H.264 stream skips

The decoder SHALL follow H.264 frame numbers with the decoding library's parameter sets. It
SHALL reject a non-IDR picture whose number is neither that of the last frame others depend on
nor its successor. After a frame that marks every earlier picture as unused, that number is 0.
Sequences permitting gaps and redundant slices with the number before them SHALL be passed
over. A slice without readable sets SHALL clear the count silently. Changed number properties
SHALL restart it under ADR 0265.

#### Scenario: A frame missing from an MP4 file

- **WHEN** an MP4 file holds an H.264 stream of 9 frames that each depend on the one before, and
  the fifth was never written
- **THEN** decoding ends with an error that says the stream goes from frame number 3 to 5

#### Scenario: A frame missing from a bare stream

- **WHEN** the same stream is decoded without a container
- **THEN** decoding ends with the same error

#### Scenario: A frame missing between frames nothing depends on

- **WHEN** a stream of 9 frames holds two frames nothing depends on after each frame that others
  depend on, and its third frame that others depend on was never written
- **THEN** decoding ends with an error that says the stream goes from frame number 1 to 3

#### Scenario: A stream that starts without an IDR picture

- **WHEN** an H.264 stream holds the last 5 frames of a longer stream and starts at a key frame
  that is no IDR picture
- **THEN** 5 frames are yielded and no error

#### Scenario: A frame missing from a stream that starts without an IDR picture

- **WHEN** that stream is decoded without its third packet
- **THEN** decoding ends with an error that says the stream goes from frame number 5 to 7

#### Scenario: Parameter sets that change in the middle of a file

- **WHEN** an FLV file of 10 frames states new parameter sets for its second half, with frame
  numbers of four bits where the first half has five
- **THEN** 10 frames are yielded and no error

#### Scenario: A frame missing after the parameter sets changed

- **WHEN** that file is written without the third frame of its second half
- **THEN** decoding ends with an error that says the stream goes from frame number 1 to 3

#### Scenario: A frame missing where the numbers wrap around

- **WHEN** a stream with frame numbers of four bits lacks the frame with the number 15, and another one lacks the frame
  with the number 0 after it
- **THEN** decoding ends with an error that says the stream goes from frame number 14 to 0, and from 15 to 1

#### Scenario: Frames missing after a picture that starts the numbers again

- **WHEN** a picture with the number 5 marks every earlier picture as unused, and the next picture has the number 6
- **THEN** decoding ends with an error that says the stream goes from frame number 0 to 6

#### Scenario: A whole stream that starts the numbers again

- **WHEN** a picture with the number 5 marks every earlier picture as unused, and the next picture has the number 1
- **THEN** every frame is yielded and no error

#### Scenario: A redundant slice of a picture that starts the numbers again

- **WHEN** that picture also has a slice of a redundant picture, which states the number 5 again
- **THEN** every frame is yielded and no error

#### Scenario: A redundant slice without its picture

- **WHEN** a picture with the number 5 is followed by a slice of a redundant picture with the number 6
- **THEN** decoding ends with an error that says the picture with the number 6 is missing

### Requirement: H.264 counts follow active frame-number properties

Receiving an H.264 parameter set SHALL NOT clear the preceding reference-frame number.
A slice whose resolved frame-number width or gaps flag differs from that of the preceding
count SHALL start a new count. IDR pictures and unreadable slice descriptions SHALL retain their
handling. ADR 0265 records this reset policy.

#### Scenario: An unused PPS before a missing frame

- **WHEN** a valid unused PPS is inserted before the 3-to-5 gap of the generated H.264 fixture
- **THEN** decoding ends with damage identifying frame numbers 3 and 5
- **AND** no frames are returned after that error

#### Scenario: An unused PPS in a complete file

- **WHEN** the same unused PPS is inserted into the complete nine-frame control
- **THEN** every decoded frame and timestamp equals the original file's output

#### Scenario: Equivalent descriptions under different identifiers

- **WHEN** a PPS switches SPS identifiers without changing the active number width or gaps flag
- **THEN** a subsequent 2-to-4 gap is still detected

#### Scenario: A new width is selected by a slice

- **WHEN** a new eight-bit SPS/PPS arrives while slices still use four-bit numbers
- **THEN** the four-bit count continues
- **AND** selecting the eight-bit PPS starts a new count whose later gaps are still detected

#### Scenario: The active gaps flag changes

- **WHEN** a slice switches to or from a PPS that permits gaps
- **THEN** the count restarts at that slice
- **AND** subsequent gaps under a gaps-forbidden PPS are still detected

### Requirement: H.264 frame numbers that skip the number they start again from

In an H.264 stream whose order counts have type 1 or 2, unless its frame numbers already show a missing frame,
the decoder SHALL end the decoding, as for a layout it does not read, at a picture that has a lower frame number
than the picture before it, is no IDR picture and does not have the number 0. Why:
`docs/adr/0610-an-h264-stream-of-which-ffmpeg-drops-a-picture-gets-no-verdict.md`.

#### Scenario: Skipped numbers that pass 0

- **WHEN** the frame numbers of a stream with order counts of type 2 are 0, 2, 4 and so on up to 14, and then 0
  and 2
- **THEN** every frame is yielded in the order it is shown in

#### Scenario: Skipped numbers that leave 0 out

- **WHEN** the frame numbers of such a stream are 0, 3, 6 and so on up to 15, and then 2 and 5
- **THEN** decoding ends with an error that says that the stream skips the frame number 0
