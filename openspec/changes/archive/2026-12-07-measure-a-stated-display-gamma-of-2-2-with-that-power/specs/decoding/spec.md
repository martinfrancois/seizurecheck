## ADDED Requirements

### Requirement: A stated display gamma of 2.2 is a transfer function of its own

The decoder SHALL take transfer code 4 of ITU-T H.273 V4 (07/2024), 8.2, Table 3, an assumed
display gamma of 2.2, as content that states a display gamma of 2.2, and mark the transfer
function as stated. FFmpeg gives the same code to a PNG whose `gAMA` chunk states 1 / 2.2 and
that has no `cICP`, `iCCP` or `sRGB` chunk. The decoder SHALL take code 5, an assumed display
gamma of 2.8, as SDR video. Both are interpretations, recorded in ADR 0332.

#### Scenario: A file with transfer code 4

- **WHEN** a PNG stream whose pictures state transfer code 4 is opened
- **THEN** the colour description holds a stated display gamma of 2.2, R'G'B' and full range
- **AND** the transfer function is marked as stated

#### Scenario: A PNG with a `gAMA` chunk of 1 / 2.2 alone

- **WHEN** an animated PNG whose only colour chunk is `gAMA` with the value 45,455 is analysed
- **THEN** the report names the transfer function `bt470m`

#### Scenario: A file with transfer code 5

- **WHEN** a frame states transfer code 5
- **THEN** the colour description holds SDR video
