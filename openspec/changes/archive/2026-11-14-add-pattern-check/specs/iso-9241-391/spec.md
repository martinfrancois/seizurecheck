# Spec Delta

## MODIFIED Requirements

### Requirement: Verdicts against ISO 9241-391 are provisional

The rule set SHALL name its standard as "ISO 9241-391", state that its limits come from the 2014
draft, and mark every verdict as provisional. Its analysis version SHALL be 4 and SHALL go up with
every change that could alter a verdict against this standard, as ADR 0032 records. Version 1
checked luminance flashes only. Version 2 checked luminance and red flashes on SDR content only.
Version 3 checked flashes only.

#### Scenario: The provisional flag

- **WHEN** a video is analysed against ITU-R BT.1702-3, Ofcom and ISO 9241-391
- **THEN** only the result of ISO 9241-391 is provisional

## ADDED Requirements

### Requirement: Regular patterns over the area limit break the limit

Under ISO 9241-391, 5.3.1, a recommendation that seizurecheck counts as a failure, a stationary
pattern SHALL fail with nine or more light-dark pairs of stripes over more than 40% of the frame,
and a changing one with six or more over more than 25%. The pixels of changing tiles count toward
the 40% too, and the time on screen is the 0.5 s the text states. A failure SHALL say that the
clause is a recommendation. The pattern-analysis capability says which stripes count.

#### Scenario: Eight and nine pairs of still stripes

- **WHEN** a still pattern of 6 or 8 light stripes on black covers more than 40% of the frame
- **THEN** the video passes under ISO 9241-391 and fails under ITU-R BT.1702-3, and with 9 light
  stripes it fails under both

#### Scenario: Half a second without a short-pattern warning

- **WHEN** stripes over 50.4% of a frame at 30 frames per second are shown for 14 frames, then
  black
- **THEN** the video passes with no warning, because the text states the time on screen itself
