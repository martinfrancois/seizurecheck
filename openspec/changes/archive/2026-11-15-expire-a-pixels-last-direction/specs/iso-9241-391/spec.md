# Spec Delta

## MODIFIED Requirements

### Requirement: Verdicts against ISO 9241-391 are provisional

The rule set SHALL name its standard as "ISO 9241-391", state that its limits come from the 2014
draft, and mark every verdict as provisional. Its analysis version SHALL be 5 and SHALL go up with
every change that could alter a verdict against this standard, as ADR 0032 records. Version 1
checked luminance flashes only. Version 2 checked luminance and red flashes on SDR content only.
Version 3 checked flashes only. Version 4 kept a pixel's last direction of change without a time
limit.

#### Scenario: The provisional flag

- **WHEN** a video is analysed against ITU-R BT.1702-3, Ofcom and ISO 9241-391
- **THEN** only the result of ISO 9241-391 is provisional
