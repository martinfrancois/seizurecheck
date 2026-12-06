## ADDED Requirements

### Requirement: A held rectangle of verified dot rows supplies stationary evidence

Under seizurecheck’s interpretation in ADR 0285, a held two-tone panel SHALL contribute stationary area only from connected rows inside complete cells of one verified in-band square lattice of disks. The detector SHALL use the original contrast, pair, area and exposure limits and date the panel from the first identical picture. It SHALL retain native motion and count overlapping pixels once in area warnings.

#### Scenario: A turned rectangular panel independently exceeds the stationary limit

- **WHEN** the 640 by 360 reproduction from issue 297 holds a 512 by 288 panel with a 20-pixel pitch at 12 degrees for half a second
- **THEN** the four pattern rules report a stationary failure against 230,400 frame pixels
- **AND** the report names the reading that uses whole-frame dot projection alone

#### Scenario: Separated panels have too little occupied area individually

- **WHEN** an eight-pixel gutter separates two subthreshold dot panels in different phases, including a gutter containing an isolated mark
- **THEN** the partial observation supplies no failure across the gutter

#### Scenario: A held panel leaves early

- **WHEN** a verified panel remains on screen for less than the rule's exposure interval
- **THEN** it supplies no stationary failure
