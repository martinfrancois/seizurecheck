## MODIFIED Requirements

### Requirement: The input file is identified by its fingerprint

The reports SHALL identify the input file by its name without any directory, its size in bytes and
the SHA3-256 fingerprint of its bytes. A verdict SHALL rest only on the bytes that this fingerprint
covers: when a part of the file changed between two readings of it, the command SHALL give no
verdict, write no report and exit with 3. The command MAY take the fingerprint while the analysis
runs. Why: `docs/adr/0503-the-analysis-starts-beside-the-first-fingerprint.md`.

#### Scenario: A known file

- **WHEN** a user checks a file whose bytes have a known SHA3-256 digest
- **THEN** the JSON report gives that digest and the file's name without its directory

#### Scenario: A part changes while the analysis runs

- **WHEN** another program changes a part of the file after the command started and before its last
  reading of the file
- **THEN** the command exits with 3 and says that the file changed
- **AND** it writes no report

#### Scenario: A file grows during the check

- **WHEN** another program adds bytes to the file while it is checked
- **THEN** the command exits with 3 and says that the file changed
