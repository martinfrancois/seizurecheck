## MODIFIED Requirements

### Requirement: Damage after a time range

With a time range, the command SHALL NOT read the frames after the margin after the range, so
damage there SHALL NOT take the verdict away, in any run and on any number of processors.

#### Scenario: A file damaged after the range

- **WHEN** a user checks with `--to 2` a 6 s animated PNG whose last frame is damaged
- **THEN** the exit code is 0, where a check of the whole file gets code 2

#### Scenario: A video damaged a few frames after the range

- **WHEN** a user checks with `--to 0.7` an FFV1 video at 25 frames per second whose 21st frame
  is damaged, eleven times
- **THEN** every check gives the same verdict, a fail, and exit code 1
