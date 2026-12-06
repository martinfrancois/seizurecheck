## MODIFIED Requirements

### Requirement: The report names a format that states no length

When the decoder notes unstated length, the JSON report SHALL give `video.unstated_length`.
The summary and HTML SHALL say that seizurecheck has no verified total length or frame count for
the selected video stream. They SHALL say that a cut at a frame boundary can look complete or,
when the decoder noted a hole in display order near the end, how many frames the hole leaves
out. No verdict SHALL change.

#### Scenario: A stream cut after a picture shown later

- **WHEN** a user checks an H.264 elementary stream cut so that two pictures are missing near its
  end
- **THEN** the verdicts are those of the frames it has, the summary says that the order its frames
  are shown in skips 2 frames near its end, and `video.unstated_length.missing_at_the_end` is 2

#### Scenario: A complete elementary stream

- **WHEN** a user checks a complete H.264 elementary stream
- **THEN** the summary says that a file cut at a frame boundary can look complete, and
  `video.unstated_length.missing_at_the_end` is null

#### Scenario: A file that states its length

- **WHEN** a user checks a non-fragmented MP4 file
- **THEN** `video.unstated_length` is null and neither report mentions the length

#### Scenario: A fragmented MP4 with no stated total duration

- **WHEN** a user checks a fragmented MP4 without a stated total duration that ends at a
  fragment boundary
- **THEN** the verdict covers its decoded frames and `video.unstated_length.missing_at_the_end`
  is null

#### Scenario: A fragmented MP4 cut with its movie-wide duration intact

- **WHEN** a user checks a fragmented MP4 cut at a fragment boundary that retains a nonzero
  Movie Extends Header
- **THEN** the summary and HTML say that the selected video stream has no verified total
  length or frame count, and `video.unstated_length.missing_at_the_end` is null
