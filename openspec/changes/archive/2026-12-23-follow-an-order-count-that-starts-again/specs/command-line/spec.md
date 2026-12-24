## MODIFIED Requirements

### Requirement: What was left out of an H.264 or HEVC recording that starts inside a stream is listed

When the decoder left out packets before the first random access picture of an H.264 or HEVC
video, or pictures after it that are shown before it, or may have left out a picture near the start
of the video because the order count of H.264 starts again there, each verdict SHALL list that as the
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

#### Scenario: An order count that starts again

- **WHEN** a user checks an H.264 stream that starts behind a recovery point message, whose first or second
  picture marks every earlier picture as unused for reference, and which shows no picture before its first
- **THEN** no verdict lists either interpretation

#### Scenario: An order count that starts again at a lower count

- **WHEN** the second picture of an H.264 stream that starts behind a recovery point message marks every
  earlier picture as unused for reference, and states a lower order count than the first
- **THEN** every verdict lists `leading-pictures-left-out` without a number
- **AND** says that FFmpeg can drop a picture near one that starts the order of the pictures again
