## ADDED Requirements

### Requirement: Results disclose the retained red trajectory restrictions

As the reporting decision in ADR 0252, every WCAG result MUST disclose the retained borrowed
66 ms red transition limit, the requirement for exactly one saturated-red endpoint, and
direction determined by entering or leaving saturated red. It MUST state that a
duration-independent colour-path reading is not evaluated. This disclosure MUST NOT imply
that WCAG itself requires the borrowed duration limit.

#### Scenario: A passing video

- **WHEN** WCAG analysis passes a video
- **THEN** the existing red interpretation explains all retained trajectory restrictions and
  the unevaluated alternative

#### Scenario: A red flash failure

- **WHEN** WCAG analysis fails a video for red flashing
- **THEN** the same disclosure accompanies the failure without claiming an alternative verdict

#### Scenario: Another standard is selected

- **WHEN** analysis selects a rule set other than WCAG
- **THEN** this WCAG-specific disclosure is absent and its existing interpretation remains
