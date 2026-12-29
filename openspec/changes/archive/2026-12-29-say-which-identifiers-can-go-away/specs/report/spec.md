## ADDED Requirements

### Requirement: Identifiers that go away

From version 1.0.0 on, removing or renaming the identifier of a rule set SHALL raise the major number of
`schema_version`, and so SHALL renaming another identifier while what it names stays. An interpretation, evidence note
or entry of `not_covered` that stops appearing because what it names is gone SHALL raise no number, and its identifier
SHALL NOT name anything else later. An unused fixed value SHALL stay in the schema until the major number goes up.

#### Scenario: Another reading takes the place of an old one

- **WHEN** a release reads an unclear passage in another way, and no report lists the interpretation of the old reading
- **THEN** the major number of `schema_version` stays
- **AND** the new reading has an identifier that no release used before

#### Scenario: A warning that is no longer given

- **WHEN** a release gives no warning of a certain kind any more
- **THEN** the schema still lists that kind
