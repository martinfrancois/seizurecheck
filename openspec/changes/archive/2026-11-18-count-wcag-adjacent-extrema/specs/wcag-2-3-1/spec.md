## ADDED Requirements

### Requirement: Luminance changes follow adjacent peaks and valleys

Under WCAG 2.2, definition of general flash and red flash thresholds, Note 2, luminance changes MUST have no duration cutoff. Equal samples MUST preserve the turning point. A reversal MUST reach the critical difference before changing the tracked direction. Smaller reversals MUST preserve the larger excursion. This filtering is an interpretation recorded in ADR 0235. Existing counting and area rules apply; red detection retains its duration interpretation.

#### Scenario: Slow triangle above the luminance threshold

- **WHEN** the whole frame repeats sRGB greys 0, 56, 79, 96, 110, 96, 79, 56 at 30 frames per second
- **THEN** WCAG fails on luminance flashing even though no two steps reach the critical difference

#### Scenario: Fades below the flash frequency limit

- **WHEN** whole-frame fades alternate between black and white with half-second holds and no more than three flashes in any second
- **THEN** WCAG passes

#### Scenario: Repeated samples

- **WHEN** every frame of the slow triangle is repeated twice at twice the frame rate
- **THEN** the WCAG verdict is unchanged

### Requirement: A WCAG time range retains its preceding turning points

A WCAG analysis limited to a time range MUST analyse frames from the beginning of the input and report only findings inside the requested range. This preserves turning points whose age has no finite upper bound.

#### Scenario: A rise begins before the usual context margin

- **WHEN** a rise begins before the finite flash-counting context and reaches its critical difference inside a requested range
- **THEN** the range uses the same turning point as whole-file analysis

#### Scenario: A small dip inside a larger rise

- **WHEN** the whole frame repeats sRGB greys 149, 162, 160, 172 at 60 frames per second
- **THEN** WCAG fails because the dip does not erase the larger rising excursion
