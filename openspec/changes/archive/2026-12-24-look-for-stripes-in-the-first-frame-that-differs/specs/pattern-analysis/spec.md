## MODIFIED Requirements

### Requirement: Rule sets with equal parameters share the work

Rule sets whose pattern parameters are equal SHALL share one pass of the pattern check, and the
result of a rule set SHALL be the same alone as together with others. The pattern check SHALL
read the luminance the flash check reads and change no flash result.

#### Scenario: Flash results on Trace's test media

- **WHEN** Trace's test media are analysed against the six rule sets
- **THEN** the digests of their flash results are those from before the pattern check

#### Scenario: Bright stripes for half a second

- **WHEN** a video at 25 frames per second turns from dark grey to still stripes whose darker
  stripes are above 160 cd/m² and shows them for 13 frames
- **THEN** it fails the NHK/JBA guideline for a pattern and passes ITU-R BT.1702-3
- **AND** both results are the same for each rule set alone and for both together, on any number of
  threads
