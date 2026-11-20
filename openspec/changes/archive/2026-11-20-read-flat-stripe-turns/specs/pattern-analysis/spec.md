## ADDED Requirements

### Requirement: Bounded flat stripes can corroborate a change of direction

Under the interpretation in ADR 0281 the pattern check SHALL count a mature pixel as changing where both its row and column place it between locally moving stripe edges on a reversing run. The native map, pair counts, exposure, components and area limits govern admission.

#### Scenario: A line supplies comparable edges

- **WHEN** at least two complete pairs of adjacent constant plateaus alternate between the same two levels at critical contrast and all internal edge positions admit a common pitch under strict one-sample quantization bounds
- **THEN** the observed boundaries delimit a run
- **AND** a third level or failed spacing inequality ends the run

#### Scenario: A bounded interval owns the turn

- **WHEN** successive runs have the same levels, count and polarity order, intersecting feasible pitch, and unique same-polarity boundary matches within one sample in both directions
- **AND** nonzero displacements agree in sign and reverse the previous observed direction
- **THEN** a stripe reads the reversal only if both its ends moved on the incoming or outgoing leg
- **AND** repeated held pictures preserve the observed turn date
- **AND** missing correspondence, conflicting displacement or one second without movement clears the history

#### Scenario: Four-second diagonal oscillation

- **WHEN** a 1008×720 grating at 45 degrees in a 1920×1080 frame oscillates by half a pixel each way with a four-second cycle and a 120-pixel period
- **THEN** the four pattern rule sets fail on the changing area

#### Scenario: A stationary center surrounded by moving stripes

- **WHEN** only the outer sixth on each side of the same grating moves
- **THEN** the supplemental reading owns no pixels in the held center and all four standards pass

#### Scenario: A moving stripe next to stationary unequal stripes

- **WHEN** the upper half oscillates while the lower half has stationary unequal stripes whose light plateau changes by one code value
- **THEN** the supplemental reading owns no stationary stripe and all four standards pass

#### Scenario: Local observations expire

- **WHEN** both axes last observed a qualifying turn less than one second ago
- **THEN** the bounded stripe is eligible while its correspondence and local edge movement hold
- **WHEN** a required turn is exactly one second old
- **THEN** that observation contributes no supplemental area

#### Scenario: The wider oscillation stops

- **WHEN** the 1120×720 diagonal grating reverses at frame 60 and freezes at frame 120 in the 30-frame-per-second stop drawing
- **THEN** the additional Changing interval covers zero-based frames 64–88 and joins the first historical interval
- **AND** the historical intervals 89–92, 95–96, 99 and 101–104 retain their bounds and no later failure appears

#### Scenario: Report the role of a bounded stripe turn

- **WHEN** bounded stripe turns change mature area at a rule's pair threshold on a reported frame
- **THEN** that rule set lists the interpretation and ADR 0281
- **AND** each failure reports whether it disappears under tile motion alone, independently and with the other evaluated lenient readings
