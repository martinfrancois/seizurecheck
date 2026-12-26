## ADDED Requirements

### Requirement: A warning when two close frames may not fit

When two frames in a row are as close as the interval within which a selected rule set merges flashes, or
closer, and the memory for such video that flashes over the whole frame is more than the analysis may
take, standard error SHALL give that estimate and the memory there is, once, unless the analysis started
with a warning. The analysis SHALL go on. Why:
`docs/adr/0652-a-pair-of-close-frames-brings-a-memory-warning-of-its-own.md`.

#### Scenario: One frame shown for 1/65 second or less

- **WHEN** a user runs `seizurecheck --no-html --memory 520MB` on a video of 640 by 360 pixels in which
  one frame is shown for 0.015 seconds and every other for 0.05
- **THEN** standard error warns with about 0.6 GB and the 0.5 GB that `--memory` allows
- **AND** standard output and the exit code are those of the run with `--memory 1GB`

#### Scenario: One frame shown for a little more than 1/65 second

- **WHEN** a user runs the same command on that video with the short frame shown for 0.0155 seconds
- **THEN** standard error is empty

#### Scenario: The analysis started with a warning

- **WHEN** a user runs `seizurecheck --no-html --memory 450MB` on the video of the first scenario
- **THEN** standard error holds the warning of the start and no other

#### Scenario: No rule set that merges flashes

- **WHEN** a user runs the command of the first scenario without ISO 9241-391 and the Trace proposal
- **THEN** standard error is empty

### Requirement: The second estimate of video whose frames are all close

At a stated frame rate that puts every two frames in a row as close as the interval within which a selected
rule set merges flashes, the second estimate SHALL count from the start what such frames take.

#### Scenario: 64 and 65 frames per second under all six rule sets

- **WHEN** a video of 1000 by 1000 pixels without a report needs 1,460 bytes per pixel and 13 for each
  frame per second above 60 by the figures for even frame times
- **THEN** at 64 frames per second the second estimate counts 1,512 bytes per pixel
- **AND** at 65 it counts 1,725
