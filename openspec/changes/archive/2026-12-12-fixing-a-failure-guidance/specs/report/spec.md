## ADDED Requirements

### Requirement: Each failure and warning links to its fixing section

The HTML report SHALL link every failure and every warning to the section of
`docs/fixing-a-failure.md` for its kind, at the same Git reference as the other links into the
repository. The page SHALL have one section for every failure kind and every warning kind of the
JSON schema. The link's fragment SHALL be the anchor of that section's heading.

#### Scenario: A luminance flash failure

- **WHEN** the HTML report shows a failure of kind luminance flash
- **THEN** it links to `docs/fixing-a-failure.md#luminance-flashes`

#### Scenario: Every kind has a section

- **WHEN** the fixing page is checked against the failure kinds and warning kinds of the JSON
  schema
- **THEN** each kind has a section whose anchor is the one the report links to for it

#### Scenario: A warning

- **WHEN** the HTML report shows a warning of kind extended flashing
- **THEN** it links to `docs/fixing-a-failure.md#extended-flashing`
