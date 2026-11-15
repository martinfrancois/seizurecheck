# Spec Delta

## ADDED Requirements

### Requirement: The area of a warning in words

The HTML report and the summary SHALL show a warning's area against the area limit without
saying what fails, because a warning changes no verdict. They SHALL name the area of an
extended-flashing warning the area near the limit.

#### Scenario: The area of a warning

- **WHEN** a pass through the relaxed tier of the NHK/JBA guideline covers the whole frame
- **THEN** the report says "Area: 100% of the frame (the area limit is 25%)." and does not say
  that more than 25% fails

#### Scenario: The area of extended flashing

- **WHEN** an extended-flashing warning of ISO 9241-391 covers the whole frame
- **THEN** the report says "Area near the limit: 100% of the frame (the area limit is 25%)."

### Requirement: Decision records linked at the release

The HTML report SHALL link each interpretation and evidence note to its decision record at the
release tag `v<version>` when the program was built by `cargo xtask dist`, and on `main` for any
other build. Refer to ADR 0161
(`docs/adr/0161-a-release-links-the-decision-records-at-its-tag.md`).

#### Scenario: A release archive

- **WHEN** `cargo xtask dist` builds version 1.2.3
- **THEN** the HTML report of that program links its records under `blob/v1.2.3/docs/adr/`

#### Scenario: A development build

- **WHEN** the program is built without `cargo xtask dist`
- **THEN** the HTML report links its records under `blob/main/docs/adr/`
