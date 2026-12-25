# report Specification Delta

## MODIFIED Requirements

### Requirement: The report names pictures dropped inside an HEVC video

When FFmpeg dropped pictures inside an HEVC or VVC video, the JSON report SHALL give `video.dropped_pictures`
with their `count`, the number of `places`, and the times `first` and `last` of the first frame after
the first and after the last place. It SHALL be null otherwise. The HTML report SHALL say the same as
the summary under its counts. No verdict SHALL change.

#### Scenario: Two recordings joined at a broken link access picture

- **WHEN** a user checks an HEVC stream at 25 frames per second that lost 3 pictures where its tenth
  frame analysed starts a sequence
- **THEN** `video.dropped_pictures` gives 3 pictures at 1 place, first and last at 9/25 s, and the HTML
  report says under its counts that FFmpeg dropped 3 pictures at 0:00.36
