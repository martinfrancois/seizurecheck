## RENAMED Requirements

- FROM: `### Requirement: The pacing allowances follow from the count`
- TO: `### Requirement: The pacing allowances apply when both directions are far enough apart`

## MODIFIED Requirements

### Requirement: The pacing allowances apply when both directions are far enough apart

ITU-R BT.1702-3 (11/2023), Annex 1, Guideline 1 accepts flashes whose leading edges are 360 ms
or more apart at 50 Hz and 334 ms or more at 60 Hz. seizurecheck SHALL have no separate test for
this, so a pixel SHALL fail on its count alone: when the rises and the falls are both that far
apart, seven transitions never fall within one second; when only one direction is, they can, and
the count still applies. This is an interpretation, recorded in ADR 0157 and ADR 0449.

#### Scenario: Leading edges 360 ms apart at 50 frames per second

- **WHEN** six flashes have leading edges 18 frames apart at 50 frames per second, 360 ms
- **THEN** the rule set passes
- **AND** it still passes at 17 frames, 340 ms, and fails at 16 frames, 320 ms

#### Scenario: Leading edges 334 ms apart at 60 frames per second

- **WHEN** six flashes have leading edges 21 frames apart at 60 frames per second, 350 ms, the
  first whole number of frames at or above 334 ms
- **THEN** the rule set passes
- **AND** it still passes at 20 frames, 333.3 ms, and fails at 19 frames, 316.7 ms

#### Scenario: Leading edges 334 ms and 333 ms apart

- **WHEN** six flashes have leading edges 334 frames apart at 1,000 frames per second, 334 ms
- **THEN** the rule set passes
- **AND** at 333 frames, 333 ms, it fails, because seven transitions then span 999 ms

## ADDED Requirements

### Requirement: The leading-edge allowance is read leniently in either direction

Every verdict under the rule set SHALL list `pacing-follows-from-the-count`, and its lenient
reading SHALL be evaluated: a pixel whose runs in either direction are each at least 334 ms apart
on the frames' times within the counting window is acceptable. This is an interpretation, recorded
in ADR 0449.

#### Scenario: Rises 360 ms apart with close falls

- **WHEN** the whole frame rises at frames 2, 11, 20 and 29 at 25 frames per second, falls one
  frame before each later rise and falls again at frame 34
- **THEN** the rule set fails, each failure rests on `pacing-follows-from-the-count` alone, and
  the video would pass under the lenient readings
- **AND** the same holds at 30 frames per second with the rises 11 frames apart and at 50 frames
  per second with the rises 18 frames apart

#### Scenario: One direction 334 ms apart at each frame rate

- **WHEN** the rises, or the falls, of seven transitions within one second are the fewest whole
  frames apart that last 334 ms or more, at 24, 24,000/1,001, 25, 30,000/1,001, 30, 50,
  60,000/1,001, 60 or 120 frames per second
- **THEN** the rule set fails, and each failure rests on `pacing-follows-from-the-count` alone
- **AND** with one frame less no failure rests on it

#### Scenario: One direction 334 ms and 333 ms apart

- **WHEN** the rises of seven transitions within one second are 334 frames apart at 1,000 frames
  per second
- **THEN** each failure rests on `pacing-follows-from-the-count` alone
- **AND** at 333 frames none does

#### Scenario: Variable frame times

- **WHEN** frames come 17, 33 and 50 ms apart in turn, with an extra frame at each change, and the
  rises of seven transitions within one second are 334 ms apart
- **THEN** each failure rests on `pacing-follows-from-the-count` alone
- **AND** with the rises 333 ms apart none does

### Requirement: ITU-R's leading edges do not reach the time by rounding

In a time base of a millisecond or finer, two runs that are 334 ms or more apart by less than a
tick SHALL count as closer when every two frames of the counting window as many frames apart last
as long or one tick less, and some last one tick less. Otherwise the times SHALL be taken as they
are. Refer to ADR 0449.

#### Scenario: Rises 8 frames apart at 24 frames per second in whole milliseconds

- **WHEN** the rises of seven transitions within one second are 8 frames apart at 24 or
  24,000/1,001 frames per second, in a file whose times are rounded to milliseconds, so that some 8
  frames last 334 ms and others 333 ms
- **THEN** no failure rests on `pacing-follows-from-the-count`
- **AND** with the rises 9 frames apart each does

#### Scenario: A frame is missing

- **WHEN** the rises of that file are 8 frames, 334 ms in its times, apart, and a frame is missing
  right after them
- **THEN** each failure rests on `pacing-follows-from-the-count` alone
