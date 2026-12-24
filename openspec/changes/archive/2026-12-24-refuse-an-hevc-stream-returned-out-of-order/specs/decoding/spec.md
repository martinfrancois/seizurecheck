# decoding Specification Delta

## ADDED Requirements

### Requirement: The pictures of an HEVC stream in the order they are shown in

The decoder SHALL end the decoding, as for a layout it does not read, at a frame of an HEVC stream that FFmpeg
returns after one that is shown later or has the same picture order count, or whose own count is not known.
Why:
`docs/adr/0616-an-hevc-stream-whose-pictures-ffmpeg-returns-out-of-order-gets-no-verdict.md`.

#### Scenario: Too few pictures stated out of order

- **WHEN** an HEVC stream states that 1 picture can come before one that is shown earlier and 2 do, in a bare
  stream, a transport stream or MP4
- **THEN** decoding ends with an error that says that FFmpeg returns the pictures in another order

#### Scenario: Too few pictures stated to keep

- **WHEN** the same stream states 2 and that 4 pictures have to be kept, where it needs 5
- **THEN** decoding ends with the same error

#### Scenario: A count that cannot be read

- **WHEN** a frame comes back whose slice header ends before its picture order count
- **THEN** decoding ends with an error that says that the order of the pictures cannot be read

#### Scenario: The right numbers

- **WHEN** the same stream states the numbers it needs
- **THEN** all 24 frames are yielded in the order they are shown in

## MODIFIED Requirements

### Requirement: Pictures dropped where an HEVC sequence starts

The notes of an HEVC video SHALL give how many pictures that say they are shown FFmpeg returned no
frame for, after the first random access picture and its leading pictures, at how many starts of a
coded video sequence, and the times of the first frame after the first and after the last of these.
Pictures the edit list leaves out SHALL NOT count. The notes SHALL give none for other video. Why:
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
