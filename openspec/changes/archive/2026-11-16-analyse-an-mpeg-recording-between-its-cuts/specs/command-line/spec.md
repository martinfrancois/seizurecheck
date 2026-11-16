## ADDED Requirements

### Requirement: What was left out of a cut MPEG recording is listed

When the decoder left out packets before the first sequence header of an MPEG-1 or MPEG-2 video,
B pictures at its start that predict from a picture before it, or a last picture that stops
before its last row, each verdict SHALL list that as the interpretation
`start-of-a-cut-recording-left-out`, `b-pictures-before-the-first-i-picture-left-out` or
`cut-last-picture-left-out`, with the number of packets or pictures, and SHALL say that a player
may show them.

#### Scenario: A transport stream cut at both ends

- **WHEN** a user checks a transport stream that starts inside a picture, 1 packet before its
  first sequence header, and stops inside its last picture
- **THEN** every verdict lists the three interpretations: the first packet of the video left
  out, 1 B picture left out, and the last picture left out

#### Scenario: A whole stream

- **WHEN** a user checks an MPEG-2 stream that starts with a sequence header and a closed group
  and ends with a whole picture
- **THEN** no verdict lists any of the three interpretations
