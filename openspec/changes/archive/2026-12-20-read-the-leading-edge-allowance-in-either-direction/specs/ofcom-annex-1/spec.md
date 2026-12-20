## RENAMED Requirements

- FROM: `### Requirement: The nine-frame allowance follows from the count`
- TO: `### Requirement: The nine-frame allowance applies when both directions are far enough apart`

## MODIFIED Requirements

### Requirement: The nine-frame allowance applies when both directions are far enough apart

Ofcom's Guidance Notes, Section 2, Annex 1 (issue of 18 July 2017), paragraph 3.1.1 accepts
flashes whose leading edges are 9 frames or more apart. seizurecheck SHALL read this as 9 frames at
the 25 frames per second of the United Kingdom, 360 ms, and every verdict under the rule set SHALL
list it as `nine-frames-are-360-ms`, whose lenient reading, 9 frames of the video, SHALL NOT be
evaluated. A pixel SHALL fail on its count alone. This is an interpretation, recorded in ADR 0157
and ADR 0449.

#### Scenario: Nine frames at 25 frames per second

- **WHEN** six flashes have leading edges 9 frames apart at 25 frames per second, 360 ms
- **THEN** the rule set passes

#### Scenario: Eight frames at 25 frames per second

- **WHEN** six flashes have leading edges 8 frames apart at 25 frames per second, 320 ms
- **THEN** the rule set fails

#### Scenario: Nine frames at 30 frames per second

- **WHEN** six flashes have leading edges 9 frames apart at 30 frames per second, 300 ms
- **THEN** the rule set fails, no failure rests on an evaluated reading, each failure names
  `nine-frames-are-360-ms` among the readings not evaluated, and the verdict under the lenient
  readings is a fail

#### Scenario: Eight frames at 30 frames per second

- **WHEN** six flashes have leading edges 8 frames apart at 30 frames per second
- **THEN** the rule set fails, and the failures remain under the lenient readings

#### Scenario: Nine frames apart in one direction

- **WHEN** seven runs fall within one second at 30 frames per second, the rises 9 frames apart and
  the falls closer
- **THEN** the rule set fails, no failure rests on an evaluated reading, and each failure names
  `nine-frames-are-360-ms` among the readings not evaluated, because a flash's leading edge can be
  its rise or its fall

## ADDED Requirements

### Requirement: Ofcom's allowance is read leniently in either direction

Every verdict under the rule set SHALL list `ofcom-pacing-follows-from-the-count`, and its lenient
reading SHALL be evaluated: a pixel whose runs in either direction are each at least 360 ms apart
on the frames' times within the counting window is acceptable. This is an interpretation,
recorded in ADR 0449.

#### Scenario: Rises 9 frames apart with close falls

- **WHEN** the whole frame changes at frames 2, 10, 11, 12, 20, 21, 29 and 30 at 25 frames per
  second, so the rises are 9 frames, 360 ms, apart and two falls 2 frames apart
- **THEN** the rule set fails, each failure rests on `ofcom-pacing-follows-from-the-count` alone,
  and the video would pass under the lenient readings

#### Scenario: One direction 360 ms apart at each frame rate

- **WHEN** the rises, or the falls, of seven transitions within one second are the fewest whole
  frames apart that last 360 ms or more, at 24, 24,000/1,001, 25, 30,000/1,001, 30, 50,
  60,000/1,001, 60 or 120 frames per second
- **THEN** the rule set fails, and each failure rests on `ofcom-pacing-follows-from-the-count`
  alone
- **AND** with one frame less no failure rests on it

#### Scenario: One direction 360 ms and 359 ms apart

- **WHEN** the rises of seven transitions within one second are 360 frames apart at 1,000 frames
  per second
- **THEN** each failure rests on `ofcom-pacing-follows-from-the-count` alone
- **AND** at 359 frames none does
