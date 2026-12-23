# Spec Delta

## ADDED Requirements

### Requirement: The summary says which pictures were dropped inside an HEVC video

When FFmpeg dropped pictures inside an HEVC video, the summary SHALL give under its first line a value
labelled "Left out" that says how many, when, that a player may show them, and that the verdicts say
nothing about them. With a time range it SHALL say that the count starts at the start of the video. Each
verdict SHALL list the interpretation `pictures-dropped-at-a-sequence-start`.

#### Scenario: Two recordings joined after the end of a sequence

- **WHEN** a user checks an HEVC stream at 25 frames per second that lost 5 pictures where its eighth
  frame analysed starts a sequence
- **THEN** the value labelled "Left out" starts with "5 pictures that FFmpeg dropped at 0:00.28"

#### Scenario: A whole stream without dropped pictures

- **WHEN** a user checks an HEVC stream whose pictures all come back
- **THEN** the summary has no such line, and no verdict lists the interpretation
