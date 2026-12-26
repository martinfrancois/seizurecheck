## ADDED Requirements

### Requirement: Count of the frames read from memory

With `--count-frames-read-from-memory`, which the help SHALL leave out, the command SHALL write one
line to standard error after a verdict. It SHALL count the frames that the detailed pattern reading
took from the latest frames in memory, each time it read one. Reports and exit codes
SHALL stay the same. Why:
`docs/adr/0501-a-check-runs-the-command-on-more-threads-than-the-runner-has.md`.

#### Scenario: One thread

- **WHEN** a video is checked with `--threads 1 --count-frames-read-from-memory --json -`
- **THEN** standard error says "frames read from memory: 0"
- **AND** the report and the exit code are the same as without the option

#### Scenario: A pattern that moves again after a long rest, on twelve threads

- **WHEN** an SDR video of 873 frames of 960 by 90 pixels at 25 frames a second is checked with
  `--threads 12 --memory 4GB --count-frames-read-from-memory --json -`, under one rule set with a
  pattern rule or under all six
- **AND** stripes in it move, rest for 420 frames and move again, after an earlier pattern that
  needs the detailed reading
- **THEN** the count is above 0
- **AND** the report is the same as on one thread

#### Scenario: Short patterns in colour, on twelve threads

- **WHEN** an SDR video in colour of 460 frames of 960 by 90 pixels at 25 frames a second is checked with
  `--threads 12 --memory 4GB --count-frames-read-from-memory --json -` under all six rule sets
- **AND** it has patterns of 45 frames, the last one starting 100 frames before the end
- **THEN** the count is above 0
- **AND** the report is the same as on one thread
