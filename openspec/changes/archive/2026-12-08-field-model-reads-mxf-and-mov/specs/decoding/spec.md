## ADDED Requirements

### Requirement: MP4 and MOV sample tables that contradict themselves are damage

The decoder SHALL end with a damage error before the first frame where the time-to-sample box of
the video track it reads times another number of samples than its sample size box holds, or where
either box states another number of entries than it holds. The error SHALL say what contradicts
what and, for a box, give its byte. Why:
`docs/adr/0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md`.

#### Scenario: A table that times another number of pictures than it holds

- **WHEN** `damaged-sample-table-timing-24-of-25-pictures.mov`, the second video track of
  `damaged-sample-table-of-second-video-track-timing-9-of-10-pictures.mp4`, or
  `damaged-sample-table-before-fragments-timing-9-of-10-pictures.mp4`, whose table in the moov
  box times the pictures before the first fragment, is decoded
- **THEN** decoding ends before the first frame with a damage error that says the sample table of
  the video track times 24 pictures and holds 25, or times 9 and holds 10

#### Scenario: A sample size box that states more sizes than it holds

- **WHEN** `damaged-sample-table-sizes-26-stated-25-held.mp4` is decoded
- **THEN** decoding ends before the first frame with a damage error that says the MP4 `stsz` box
  at byte 6183 states 26 samples and holds 100 bytes of sizes, where they take 104

#### Scenario: Sample tables as tools write them

- **WHEN** a file with a timecode track and audio tracks beside the video, a variable frame rate
  and a turn, two video tracks, an empty table before DASH-style fragments, or a table of the
  first 10 pictures before the fragments is decoded, or the intact first track of
  `damaged-sample-table-of-second-video-track-timing-9-of-10-pictures.mp4`
- **THEN** it yields every picture and no error
