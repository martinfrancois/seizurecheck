## MODIFIED Requirements

### Requirement: A time range reports the whole file's flash failures

For the rule sets that count transitions between turning points, analysis before a time range
SHALL start at the first input frame. The Trace Center 2024 proposal SHALL read two counting
windows plus their additional lookback. Flash failures within the range SHALL match the whole
file's frames, counts and areas. Edge warnings and pattern results can differ. A relaxed-tier
duration failure SHALL start at the range boundary when flashing began earlier (ADR 0157).

#### Scenario: A range long after a pixel's last change

- **WHEN** half of the frame rises at 1 s and holds its level, the whole frame changes seven
  times in turn from 9 s, 100 ms apart, and the video is checked against ITU-R BT.1702-3 from
  8.5 s to 10 s
- **THEN** the check reads from the first frame and reports the failure that a check of the
  whole file reports, on the same frames and with the same area

#### Scenario: WCAG context before a range

- **WHEN** a range is checked against WCAG 2.3.1, ITU-R BT.1702-3, Ofcom, ISO 9241-391 or the
  NHK/JBA guideline, alone or with other rule sets
- **THEN** analysis starts at the first input frame

#### Scenario: Bounded context before a range

- **WHEN** a range is checked against the Trace Center 2024 proposal alone
- **THEN** the margin before it is 2.101 s
