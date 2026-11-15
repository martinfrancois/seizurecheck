# Spec Delta

## ADDED Requirements

### Requirement: A time range reports the whole file's flash failures

The margin before a time range SHALL hold two counting windows and the times the chosen rule sets
look further back, so that a flash failure on the frames of the range is the one a check of the
whole file reports there, with the same count of transitions and the same area. A warning or a
pattern result at an edge of the range can differ, and a failure for the duration of a relaxed
tier starts at the range when the flashing began before it, as ADR 0157 records.

#### Scenario: A range long after a pixel's last change

- **WHEN** half of the frame rises at 1 s and holds its level, the whole frame changes seven
  times in turn from 9 s, 100 ms apart, and the video is checked against ITU-R BT.1702-3 from
  8.5 s to 10 s
- **THEN** the check starts to read at 1.434 s, after the rise at 1 s, and reports the failure
  that a check of the whole file reports, on the same frames and with the same area

#### Scenario: The margin before a range

- **WHEN** a range is checked against WCAG 2.3.1
- **THEN** the margin before it is 2.066 s
- **AND** against the Trace proposal it is 2.101 s, against the NHK/JBA guideline 5.066 s,
  against ITU-R BT.1702-3 or Ofcom 7.066 s, and against ISO 9241-391 or all six rule sets 7.066 s
  plus 1/65 s
