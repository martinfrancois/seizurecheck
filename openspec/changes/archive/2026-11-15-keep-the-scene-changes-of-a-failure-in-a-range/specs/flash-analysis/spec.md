# Spec Delta

## ADDED Requirements

### Requirement: A failure for scene changes in a time range keeps the area of its scene changes

In an analysis of a time range, a failure for scene changes that the range reports from its first
frame SHALL still start there, and its area SHALL be the most pixels of one scene change among all
its frames the analysis read, those of the margin before the range included. This is recorded in
ADR 0173.

#### Scenario: A time range that starts inside a failure for scene changes

- **WHEN** the whole 4 by 4 frame of a video at 30 frames per second changes between black and
  white at the frames 30, 32, 34 and 36, and the NHK/JBA rule set analyses the time range from
  1.5 s, whose frames hold no scene change
- **THEN** the range has one failure for scene changes, from frame 45 to frame 59, with all 16
  pixels as its area, as the failure of the whole video from frame 36 to frame 59 has
