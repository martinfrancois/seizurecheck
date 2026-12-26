# release-archive Delta

## ADDED Requirements

### Requirement: A release has the schema of its JSON report

The release workflow MUST publish `report.schema.json`, a copy of
`crates/seizurecheck-report/schema/report.schema.json` at the tag of the release, listed in
`checksums.txt` and covered by the attestation.
Why: `docs/adr/0662-each-release-has-the-schema-of-its-json-report.md`.

#### Scenario: A stored report is checked later

- **WHEN** the program of release 1.2.3 wrote a report
- **THEN** `https://github.com/martinfrancois/seizurecheck/releases/download/v1.2.3/report.schema.json`
  MUST be the schema that states the report's `schema_version`

#### Scenario: The release files are built without publishing

- **WHEN** the release workflow is started by hand
- **THEN** its files MUST hold `report.schema.json`, and `checksums.txt` MUST have its lines
