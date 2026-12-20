## RENAMED Requirements

- FROM: `### Requirement: The nine-frame allowance follows from the count`
- TO: `### Requirement: The nine-frame allowance applies when both directions are far enough apart`

## MODIFIED Requirements

### Requirement: The nine-frame allowance applies when both directions are far enough apart

Ofcom's Guidance Notes, Section 2, Annex 1 (issue of 18 July 2017), paragraph 3.1.1 accepts
flashes whose leading edges are 9 frames or more apart. seizurecheck SHALL read this as 360 ms, 9
frames at 25 frames per second, and every verdict SHALL list it as `nine-frames-are-360-ms`. Its
lenient reading SHALL be evaluated: a pixel whose runs in both directions are each at least 9 frames
of the video apart is acceptable. A pixel SHALL fail on its count alone. Refer to ADR 0157 and
ADR 0449.

#### Scenario: Nine frames at 25 frames per second

- **WHEN** six flashes have leading edges 9 frames apart at 25 frames per second, 360 ms
- **THEN** the rule set passes

#### Scenario: Eight frames at 25 frames per second

- **WHEN** six flashes have leading edges 8 frames apart at 25 frames per second, 320 ms
- **THEN** the rule set fails

#### Scenario: Nine frames at 30 frames per second

- **WHEN** six flashes have leading edges 9 frames apart at 30 frames per second, 300 ms
- **THEN** the rule set fails, its verdict lists `nine-frames-are-360-ms`, each failure rests on
  it alone, read leniently as 9 frames of the video (ADR 0165), and the video would pass under the
  lenient readings

#### Scenario: Eight frames at 30 frames per second

- **WHEN** six flashes have leading edges 8 frames apart at 30 frames per second
- **THEN** the rule set fails, and the failures remain under the lenient readings

#### Scenario: Nine frames apart in one direction

- **WHEN** seven runs fall within one second at 30 frames per second, the rises 9 frames apart and
  the falls closer
- **THEN** the rule set fails, no failure rests on one reading alone, and the video would pass under
  the lenient readings, because it takes both the 9 frames of the video and the allowance in either
  direction to accept it

## ADDED Requirements

### Requirement: Ofcom's allowance is read leniently in either direction

Every verdict under the rule set SHALL list `ofcom-pacing-follows-from-the-count`, and its lenient
reading SHALL be evaluated: a pixel whose runs in either direction are each at least 360 ms apart
on the frames' times within the counting window is acceptable. This is an interpretation, recorded
in ADR 0449.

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

### Requirement: Ofcom's leading edges do not reach the time by rounding

In a time base of a millisecond or finer, two runs that are 360 ms or more apart by less than a
tick SHALL count as closer when every two frames of the counting window as many frames apart last
as long or one tick less, and some last one tick less. Otherwise the times SHALL be taken as they
are. Refer to ADR 0449.

#### Scenario: 24 frames per second in whole milliseconds

- **WHEN** the rises of seven transitions within one second are 9 frames apart at 24,000/1,001 frames
  per second, in a file whose times are rounded to milliseconds
- **THEN** each failure rests on `ofcom-pacing-follows-from-the-count` alone
- **AND** at 8 frames none does

#### Scenario: Two pairs that reach 360 ms by rounding

- **WHEN** the rises of seven transitions within one second are 18 frames apart at 50.05 frames
  per second, and the times rounded to milliseconds put them 360 ms apart
- **THEN** no failure rests on `ofcom-pacing-follows-from-the-count` alone
