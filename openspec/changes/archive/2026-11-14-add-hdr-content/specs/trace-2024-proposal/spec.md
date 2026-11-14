# Spec Delta

## MODIFIED Requirements

### Requirement: The rule set is labelled as a proposal

The rule set SHALL name itself "Trace Center 2024 proposal" and SHALL say in its edition that it
is the proposal of 17 December 2024 and not a standard. Its analysis version SHALL be 2 and SHALL
go up with every change that could alter a verdict against the proposal, as ADR 0032 records.
Version 1 checked SDR content only.

#### Scenario: The label of the rule set

- **WHEN** a video is analysed against the Trace Center 2024 proposal
- **THEN** the result names the proposal, analysis version 2, and says that it is not a standard

## ADDED Requirements

### Requirement: HDR content has a reference luminance of 200 cd/m2

Under the Trace Center 2024 proposal, definition of the reference luminance, PQ and HLG content
SHALL have a reference of 200 cd/m2 on the luminance of ITU-R BT.2100's transfer functions. The
critical difference SHALL be the same shares of it as for SDR content: 10% of the reference,
20 cd/m2, with the darker state below 80% of it, 160 cd/m2, and a Michelson contrast of 1/17 or
more above that. A verdict on such content SHALL list `pq-at-its-absolute-luminance` or
`hlg-on-a-1000-cd-m2-display`.

#### Scenario: PQ, a contrast of exactly 1/17 at exactly 160 cd/m2

- **WHEN** 10-bit PQ content flashes between (624, 505, 435), exactly 160 cd/m2, and (516, 576,
  545), exactly 180 cd/m2
- **THEN** each change is a transition

#### Scenario: PQ, 20 cd/m2 above a darker state below 160 cd/m2

- **WHEN** 10-bit PQ content flashes between grey 509, 99.91 cd/m2, and grey 526, 121.08 cd/m2
- **THEN** each change is a transition, and with grey 525, 119.73 cd/m2, none is

#### Scenario: PQ, a contrast on both sides of 1/17 at 1,000 cd/m2

- **WHEN** 10-bit PQ content flashes between grey 723, 1,004.19 cd/m2, and grey 735, a contrast of
  0.0627
- **THEN** each change is a transition, and with grey 734, a contrast of 0.0575, none is

#### Scenario: PQ, the darker state on both sides of 160 cd/m2

- **WHEN** 10-bit PQ content flashes between grey 563, 182.58 cd/m2, and grey 551, 159.97 cd/m2,
  or grey 552, 161.75 cd/m2
- **THEN** each change is a transition with either darker state: 22.61 cd/m2 below 160 cd/m2 and
  a contrast of 0.0605 above it

#### Scenario: HLG at 12 bit, 20 cd/m2 above black

- **WHEN** 12-bit HLG content flashes between black and grey 1446, 20.04 cd/m2
- **THEN** each change is a transition, and with grey 1445, 19.9957 cd/m2, none is
