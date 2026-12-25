# command-line Specification Delta

## ADDED Requirements

### Requirement: What was left out at the start of a VVC video is listed

When FFmpeg left out pictures at the start of a VVC video, each verdict SHALL list that as the interpretation
`leading-pictures-left-out`, with their number, and SHALL say that a player may show them. Why:
`docs/adr/0625-the-pictures-of-a-vvc-stream-that-ffmpeg-does-not-return-are-counted.md`.

#### Scenario: A VVC recording that starts at a gradual decoding refresh picture

- **WHEN** a user checks a VVC video that starts 16 pictures before its first recovery point
- **THEN** every verdict lists the interpretation with 16 pictures that come before the point from which every
  picture can be decoded whole

## MODIFIED Requirements

### Requirement: The summary says which pictures were dropped inside an HEVC video

When FFmpeg dropped pictures inside an HEVC or VVC video, the summary SHALL give under its first line a value
labelled "Left out" that says how many, when, that a player may show them, and that the verdicts say nothing
about them. For VVC it SHALL say that the number can include pictures that are not to be shown. With a time
range it SHALL say that the count starts at the start of the video. Each verdict SHALL list the interpretation
`pictures-dropped-at-a-sequence-start`.

#### Scenario: Two recordings joined after the end of a sequence

- **WHEN** a user checks an HEVC stream at 25 frames per second that lost 5 pictures where its eighth
  frame analysed starts a sequence
- **THEN** the value labelled "Left out" starts with "5 pictures that FFmpeg dropped at 0:00.28"

#### Scenario: A whole stream without dropped pictures

- **WHEN** a user checks an HEVC stream whose pictures all come back
- **THEN** the summary has no such line, and no verdict lists the interpretation

#### Scenario: A VVC video that lost pictures

- **WHEN** a user checks a VVC video at 25 frames per second that lost 4 pictures before the time 0.96 s
- **THEN** the value labelled "Left out" starts with "4 pictures that FFmpeg dropped at 0:00.96" and says that the
  number can include pictures that the stream marks as not to be shown
