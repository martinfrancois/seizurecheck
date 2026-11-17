## MODIFIED Requirements

### Requirement: The report names a format that states no length

When the decoder notes that a file states no length, the JSON report SHALL give
`video.unstated_length`, and the summary and the HTML report SHALL say that the file states
neither its length nor its number of frames, and that a file cut at a frame boundary looks
complete, or, when the decoder noted a hole in display order near the end, how many frames the
hole leaves out. No verdict SHALL change. Why:
`docs/adr/0217-a-cut-at-a-frame-boundary-of-a-stream-that-states-no-length-is-named.md`.

#### Scenario: A stream cut after a picture shown later

- **WHEN** a user checks an H.264 elementary stream cut so that two pictures are missing near its
  end
- **THEN** the verdicts are those of the frames it has, the summary says that the order its frames
  are shown in skips 2 frames near its end, and `video.unstated_length.missing_at_the_end` is 2

#### Scenario: A complete elementary stream

- **WHEN** a user checks a complete H.264 elementary stream
- **THEN** the summary says that a file cut at a frame boundary looks complete, and
  `video.unstated_length.missing_at_the_end` is null

#### Scenario: A file that states its length

- **WHEN** a user checks an MP4 file
- **THEN** `video.unstated_length` is null and neither report mentions the length
