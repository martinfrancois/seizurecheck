# Spec Delta

## ADDED Requirements

### Requirement: DNxHD and DNxHR with whole chroma

Decoding SHALL end with an error that seizurecheck does not read the video, whose reason names the
4:4:4 chroma and what to do, at the first packet whose DNxHD or DNxHR frame header states 4:4:4
chroma. Why: `docs/adr/0485-dnxhd-and-dnxhr-with-whole-chroma-are-refused.md`.

#### Scenario: A DNxHR 444 file

- **WHEN** `dnxhr-444.mov` or `dnxhr-444.mxf` is opened
- **THEN** opening fails with an error that seizurecheck does not read the video, whose reason names
  the 4:4:4 chroma, before any frame

#### Scenario: A DNxHR 444 file with R'G'B'

- **WHEN** `dnxhr-444-rgb.mov` is checked, whatever `--threads` is
- **THEN** the error is the same, and does not call the file damaged

#### Scenario: DNxHD and DNxHR without whole chroma

- **WHEN** a DNxHD or DNxHR file of 4:2:2 chroma in MOV or MXF is decoded
- **THEN** its frames are handed out
