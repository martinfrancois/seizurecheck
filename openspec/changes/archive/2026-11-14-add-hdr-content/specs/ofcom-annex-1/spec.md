# Spec Delta

## MODIFIED Requirements

### Requirement: The rule set states its edition and analysis version

The rule set SHALL name its standard as "Ofcom Guidance Notes, Section 2, Annex 1" and its edition
as the issue of 18 July 2017, and its verdicts are not provisional. Its analysis version SHALL be
3 and SHALL go up with every change that could alter a verdict against this standard, as ADR 0032
records. Version 1 checked luminance flashes only. Version 2 checked luminance and red flashes on
SDR content only.

#### Scenario: The first analysis version

- **WHEN** a result names analysis version 1
- **THEN** it covers luminance flashes only

#### Scenario: The second analysis version

- **WHEN** a result names analysis version 2
- **THEN** it covers SDR content only

#### Scenario: The third analysis version

- **WHEN** a video is analysed against this rule set
- **THEN** the result names Ofcom Guidance Notes, Section 2, Annex 1, the issue of 18 July 2017,
  analysis version 3, not provisional

## ADDED Requirements

### Requirement: HDR content gets the SDR limits on its displayed luminance

The annex has no rule for HDR content. For PQ and HLG content the rule set SHALL apply the limits
of paragraph 3 to the displayed luminance: a change of 20 cd/m2 or more with the darker state
below 160 cd/m2 is a transition, and a change between two states of 160 cd/m2 or more is none.
This is the stricter of the two readings, an interpretation recorded in ADR 0042.

#### Scenario: PQ, 20 cd/m2 above black

- **WHEN** 10-bit PQ content flashes between black and grey 377, 20.07 cd/m2
- **THEN** each change is a transition, and with grey 376, 19.80 cd/m2, none is

#### Scenario: HLG, 20 cd/m2 above a darker state below 160 cd/m2

- **WHEN** 10-bit HLG content flashes between grey 616, 100.29 cd/m2, and grey 644, 120.36 cd/m2
- **THEN** each change is a transition, and with grey 643, 119.57 cd/m2, none is

#### Scenario: Bright states

- **WHEN** 10-bit PQ content flashes between grey 552, 161.75 cd/m2, and grey 563, 182.58 cd/m2
- **THEN** no change is a transition

#### Scenario: The interpretations of a verdict on HDR content

- **WHEN** PQ or HLG content is analysed against this rule set
- **THEN** the verdict lists `no-hdr-rule-so-the-sdr-limits-apply` and
  `pq-at-its-absolute-luminance` or `hlg-on-a-1000-cd-m2-display`
