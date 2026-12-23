# Spec Delta

## ADDED Requirements

### Requirement: The core finds slow inversions of the picture

Where a rule set counts slow inversions, the analysis core SHALL also count, at every frame as it
arrives, the pixels with a transition between turning points that is stronger than the strength limit
of its rule for scene changes, and SHALL find in them the inversions that undo the change of the
picture before them. The number of threads SHALL NOT change what it finds. Refer to ADR 0530
(`docs/adr/0530-an-inversion-counts-however-long-it-takes.md`).

#### Scenario: Slow inversions in a batch

- **WHEN** a checkerboard over the whole frame of a video at 25 frames per second inverts every 6
  frames in two steps 120 ms apart
- **THEN** the NHK/JBA guideline fails for scene changes
- **AND** the result is the same with one thread and with four
