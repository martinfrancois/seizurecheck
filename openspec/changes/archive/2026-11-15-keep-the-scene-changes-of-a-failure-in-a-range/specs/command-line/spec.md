# Spec Delta

## ADDED Requirements

### Requirement: A time range keeps the area of a failure for scene changes

When a failure for scene changes reaches into a time range from the margin before it, the JSON
report, the HTML report and the summary SHALL give the largest scene change of its frames in the
margin too. A failure for scene changes that began more than 3 s before the range can give a
different area from the whole file's, as ADR 0173 records.

#### Scenario: A range that holds only the end of a failure for scene changes

- **WHEN** a video flashes from 3 s to 4 s and a user checks it against the NHK/JBA guideline with
  `--from 4.7 --to 8`, after the last scene change of its failure
- **THEN** the exit code is 1
- **AND** the JSON report holds one failure for scene changes, from 4.7 s, over the whole frame
- **AND** the summary and the HTML report say "Largest scene change: 100% of the frame"
