## ADDED Requirements

### Requirement: The report names the start that was left out

When the decoder left out the start of a video, the JSON report SHALL give `video.start_left_out`
with `length`, from the earliest picture time the file states to the first frame analysed, or null
where the file states none or has an edit list, and `certain`, false where the decoder cannot tell
whether pictures were left out. Otherwise it SHALL be null. The HTML report SHALL say the same as the
summary under its counts. No verdict SHALL change.

#### Scenario: An H.264 transport stream cut inside a group

- **WHEN** a user checks an H.264 transport stream at 25 frames per second whose first frame
  analysed comes 11 frames after the first picture it holds
- **THEN** `video.start_left_out.length` is 11/25 s and `certain` is true, and the HTML report says
  under its counts that the first 0:00.44 of the video was left out

#### Scenario: A whole stream

- **WHEN** a user checks a stream that starts with an IDR picture
- **THEN** `video.start_left_out` is null and the HTML report does not mention a start left out
