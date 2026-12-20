## ADDED Requirements

### Requirement: What was left out of an H.264 or HEVC recording that starts inside a stream is listed

When the decoder left out packets before the first random access picture of an H.264 or HEVC
video, or pictures after it that are shown before it, each verdict SHALL list that as the
interpretation `start-before-the-first-random-access-picture-left-out` or
`leading-pictures-left-out`, with the number where it is known, and SHALL say that a player may
show them.

#### Scenario: An H.264 transport stream cut inside a group

- **WHEN** a user checks an H.264 transport stream that starts 8 packets before an I picture after
  a recovery point message
- **THEN** every verdict lists both interpretations

#### Scenario: A whole stream

- **WHEN** a user checks a stream that starts with an IDR picture
- **THEN** no verdict lists either interpretation

### Requirement: The summary says under its first line that the start was left out

When the decoder left out the start of a video of any codec, the summary SHALL follow its first
line, and any line labelled "Checked", with a value labelled "Left out". It SHALL say how long the
start is where the file states times, that it predicts from pictures the file does not hold, that the
verdicts say nothing about it, and that the times count from the first frame after it. Where the
decoder cannot tell whether pictures were left out, it SHALL say that some possibly were.

#### Scenario: A recording that starts 11 frames before the first frame analysed

- **WHEN** a user checks an H.264 transport stream at 25 frames per second whose first frame
  analysed comes 11 frames after the first picture it holds
- **THEN** the value labelled "Left out" starts with "the first 0:00.44 of the video"

#### Scenario: A recording that states no times

- **WHEN** a user checks an MPEG-2 elementary stream that starts inside a sequence and whose
  packets state no time
- **THEN** the value labelled "Left out" starts with "the start of the video"

#### Scenario: A recording whose leading pictures cannot be counted

- **WHEN** the decoder cannot tell whether a stream has pictures that FFmpeg leaves out after its
  first random access picture, and the file states no earlier time
- **THEN** the value labelled "Left out" starts with "possibly pictures at the start of the video"

#### Scenario: A video that starts with a picture decoding can start at

- **WHEN** a user checks a stream that starts with an IDR picture
- **THEN** the summary has no line labelled "Left out"
