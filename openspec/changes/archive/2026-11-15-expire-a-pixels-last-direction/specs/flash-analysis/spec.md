# Spec Delta

## MODIFIED Requirements

### Requirement: Runs are counted in a half-open second

Consecutive transitions of a pixel in the same direction, each less than one second after the one
before, SHALL form one run, which counts once, at the frame of its first transition. A transition
one second or more after the pixel's last one SHALL start a run. A pixel exceeds a transition limit at a frame when more runs than the
limit started less than one second before that frame's time or at it. Times SHALL be compared as
exact rational numbers. This is an interpretation, recorded in ADR 0157.

#### Scenario: Seven runs spanning exactly one second

- **WHEN** the first and the seventh run of a pixel start exactly 1 s apart, at 24, 25, 30, 50 or
  60 frames per second
- **THEN** the pixel does not exceed a limit of six

#### Scenario: Seven runs spanning one frame less than a second

- **WHEN** the first and the seventh run of a pixel start one frame less than 1 s apart
- **THEN** the pixel exceeds a limit of six

#### Scenario: Thirty frames at 30,000/1,001 frames per second

- **WHEN** the first and the seventh run of a pixel start 30 frames apart at 30,000/1,001 frames
  per second, 1.001 s
- **THEN** the pixel does not exceed a limit of six
- **AND** with 29 frames, 0.9676 s, it does

#### Scenario: A rise exactly one second after the last rise

- **WHEN** a pixel rises at frame 2 of a video at 30 frames per second, rises again at frame 32
  and then changes six more times in turn, two frames apart
- **THEN** the rise at frame 32 starts a run, the first of seven within one second, and ITU-R
  BT.1702-3, Ofcom and ISO 9241-391 fail

#### Scenario: A rise one frame less than a second after the last rise

- **WHEN** the second rise comes at frame 31 instead and the six changes follow it in the same way
- **THEN** it continues the run of the first rise, six runs follow, and the three rule sets pass

#### Scenario: Rises less than a second apart for many seconds

- **WHEN** a pixel rises seven times, 27 frames apart at 30 frames per second, and then changes
  six times in turn within one second of the last rise, the first of them a fall
- **THEN** the seven rises are one run, which began more than five seconds before the changes,
  and the three rule sets pass

#### Scenario: A rise long after the last rise

- **WHEN** half of the frame rises at 1 s and holds its level, the other half never changes, and
  from 9 s the whole frame changes seven times in turn, 100 ms apart, the first of them a rise
- **THEN** the rise at 9 s starts a run on both halves, and ITU-R BT.1702-3 fails on the whole
  frame at the seventh change

### Requirement: A time range reads the span of the warning before it

Under a rule set that warns of extended flashing, a time range SHALL read at least the five
seconds of the span before the range, plus two counting windows and the intervals each frame of
the span looked back over, so that every frame of the span counts the runs a check of the whole
file counts there. The warning SHALL hold the frames of the range only.

#### Scenario: Flashing that began before the range

- **WHEN** 17 of 64 pixels change every 7 frames at 30 frames per second up to frame 322 of 14 s,
  and the range starts at 9 s
- **THEN** ITU-R BT.1702-3 has one warning of extended flashing from frame 270 to frame 330

#### Scenario: A range after the flashing

- **WHEN** the range of the same video starts at 12 s
- **THEN** ITU-R BT.1702-3 has no warning of extended flashing
