## MODIFIED Requirements

### Requirement: A picture stored on its side gets the verdicts of the same picture stored upright

A file that asks for a turn by 90 degrees, in its container or in its pictures, SHALL get the
verdicts, the findings, the places and the still frames of a file that stores the same pictures
upright, under every rule set and every viewing condition. The reports SHALL differ only in the
file's name, size and digest and the interpretation of the turn. This is an interpretation,
recorded in ADR 0365 and ADR 0432.

#### Scenario: A flash stored on its side

- **WHEN** a user checks 540 by 960 pictures with a block of 120 by 120 pixels flashing, stored
  upright, and the same pictures stored as 960 by 540 with a turn of 90 degrees in MP4 and in MOV,
  and in MP4 with the turn in a display orientation message
- **THEN** every rule set passes for all four files, with equal JSON reports apart from the
  file's name, size and digest and the turn's interpretation

#### Scenario: Fine stripes stored on their side

- **WHEN** a user checks 540 by 960 pictures of horizontal stripes 2 pixels a pair, stored upright
  and stored on their side
- **THEN** every rule set passes for each file, with equal reports apart from the file's name,
  size and digest and the turn's interpretation

#### Scenario: Coarse stripes stored on their side under a stated screen

- **WHEN** a user checks 540 by 960 pictures of vertical stripes 70 pixels a pair with a screen
  of 480 by 270 mm viewed from 600 mm, stored upright and stored on their side
- **THEN** ITU-R BT.1702-3, Ofcom and NHK/JBA fail and the other rule sets pass for each file,
  with equal reports apart from the file's name, size and digest and the turn's interpretation,
  and equal still frames

#### Scenario: A flash stored on its side on a small screen

- **WHEN** a user checks the flashing block with a screen of 480 by 270 mm viewed from 200 mm,
  stored upright and stored on its side
- **THEN** WCAG 2.3.1 and the Trace 2024 proposal fail and the other rule sets pass for each file,
  with equal reports apart from the file's name, size and digest and the turn's interpretation,
  and equal still frames

#### Scenario: An interlaced picture stored on its side

- **WHEN** a user checks an interlaced file whose pictures ask for a turn by 90 degrees
- **THEN** the field model measures no field, the summary and the reports name the reason, and
  the verdicts are those of the turned frames

## ADDED Requirements

### Requirement: A file that asks for two turns gets no verdict

A file whose container's display matrix and the pictures of its stream ask for different turns,
or whose pictures ask for different turns, SHALL get no verdict and exit with code 2, and the
message SHALL name both turns. This is an interpretation, recorded in ADR 0432.

#### Scenario: The container and the stream turn two ways

- **WHEN** a user checks `unproven-display-orientation-against-the-container.mp4`
- **THEN** the command prints that it does not read the layout of the video at frame 1, that the
  file asks in two ways how to show the picture, turned by 90 degrees clockwise and turned by 90
  degrees counter-clockwise, and that there is no verdict
- **AND** the exit code is 2
