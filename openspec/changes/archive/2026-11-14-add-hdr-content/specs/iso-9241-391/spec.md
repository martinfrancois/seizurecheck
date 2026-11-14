# Spec Delta

## MODIFIED Requirements

### Requirement: Verdicts against ISO 9241-391 are provisional

The rule set SHALL name its standard as "ISO 9241-391", state that its limits come from the 2014
draft, and mark every verdict as provisional. Its analysis version SHALL be 3 and SHALL go up with
every change that could alter a verdict against this standard, as ADR 0032 records. Version 1
checked luminance flashes only. Version 2 checked luminance and red flashes on SDR content only.

#### Scenario: The provisional flag

- **WHEN** a video is analysed against ITU-R BT.1702-3, Ofcom and ISO 9241-391
- **THEN** only the result of ISO 9241-391 is provisional

## ADDED Requirements

### Requirement: HDR content gets the SDR limits on its displayed luminance

The 2014 draft has no rule for HDR content. For PQ and HLG content the rule set SHALL apply the
limits of 5.2.1 to the displayed luminance: a change of 20 cd/m2 or more with the darker state
below 160 cd/m2 is a transition, and a change between two states of 160 cd/m2 or more is none.
This is the stricter of the two readings, an interpretation recorded in ADR 0042.

#### Scenario: HLG, 20 cd/m2 above black

- **WHEN** 10-bit HLG content flashes between black and grey 362, 20.12 cd/m2
- **THEN** each change is a transition, and with grey 361, 19.96 cd/m2, none is

#### Scenario: PQ at 12 bit, 20 cd/m2 above black

- **WHEN** 12-bit PQ content flashes between black and grey 1507, 20.0019 cd/m2
- **THEN** each change is a transition, and with grey 1506, 19.94 cd/m2, none is

#### Scenario: Bright states

- **WHEN** 10-bit HLG content flashes between grey 687, 160.66 cd/m2, and grey 706, 183.06 cd/m2
- **THEN** no change is a transition

#### Scenario: The interpretations of a verdict on HDR content

- **WHEN** PQ or HLG content is analysed against this rule set
- **THEN** the verdict lists `no-hdr-rule-so-the-sdr-limits-apply` and
  `pq-at-its-absolute-luminance` or `hlg-on-a-1000-cd-m2-display`
