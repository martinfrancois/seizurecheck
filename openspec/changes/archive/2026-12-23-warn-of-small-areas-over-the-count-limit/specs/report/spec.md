## MODIFIED Requirements

### Requirement: Warnings are apart from the verdict

Each rule set's entry SHALL list its warnings apart from its failures, such as extended flashing,
the use of the NHK/JBA relaxed tier and the pattern warnings, each with its clause, time span and
the area it is about against its area limit. An uncounted pattern SHALL also give its pixels whose
stripes do not continue to the next line and those whose stripes cross like a checkerboard. A
warning SHALL NOT change the verdict, as ADR 0035 decides.

#### Scenario: Extended flashing in a passing video

- **WHEN** a video passes ITU-R BT.1702-3 and flashes near the limit for 6 s
- **THEN** the entry has verdict `pass` and one warning of kind extended flashing with its time
  span

#### Scenario: Extended flashing on a small area

- **WHEN** 2% of the frame flashes over the count limit for 6 s and the video passes ITU-R BT.1702-3
- **THEN** the warning gives 2% of the frame against the area limit of 25%, which it is not over

#### Scenario: A pass through the relaxed tier

- **WHEN** 100% of the frame flashes 4 times per second under the NHK/JBA guideline and stays
  within every limit of the relaxed tier
- **THEN** the entry has verdict `pass` and one warning of kind relaxed tier, clause
  "rule 1 (3)", with 100% of the frame against the limit of more than 25%
