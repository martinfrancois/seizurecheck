# release-reference-results Specification

## Purpose
Expose recorded per-video outcomes, their analysis versions and comparisons with preceding
releases in `reference-results.json`. Keep checked expectations distinct from measured results.

## Requirements

### Requirement: Pinned reference results in the release

`cargo xtask reference-results [--previous FILE] OUT` MUST write `reference-results.json`
from checked-in results and expectations. The file MUST retain the tool version and each rule
set's standard, edition, analysis version and Trace results digest. The command MUST run without
fetching or analysing footage.

#### Scenario: Trace video verdicts

- **WHEN** a release writes its reference results
- **THEN** the `trace` object MUST list each video covered by the Trace digests by its set and test name
- **AND** it MUST give seizurecheck's verdict for each rule set checked on that video and name the broken limits for a fail
- **AND** this MUST include the NHK/JBA results for Trace's scene-change set

#### Scenario: Recorded real footage and checked expectations

- **WHEN** a release writes its reference results
- **THEN** `real_footage` MUST copy the recorded verdicts and their recorded analysis versions, or the recorded reason there is no verdict
- **AND** a whole-file result and each time range MUST retain their separate recording keys
- **AND** `pattern_tests` MUST list each synthetic pattern test's expected pattern verdicts
- **AND** `documented_rebuilds` MUST list each rebuild's expected verdicts and the expected kind of flash for a fail

### Requirement: Compare with the preceding release of the same format

When given `--previous`, the command MUST read a preceding file of its own format only. It MUST
retain the rule-set comparison of analysis versions and Trace digests in `changes`, and MUST
provide `video_verdict_changes` for Trace and real footage. It MUST find rule sets that
the file names without their edition, as version 0.7.1 does. Why: ADR 0318 and
`docs/adr/0731-an-identifier-of-a-rule-set-names-one-edition-and-never-moves.md`.

#### Scenario: The same video changes verdict

- **WHEN** the same source, video key and rule set have opposite verdicts in two consecutive releases
- **THEN** `video_verdict_changes` MUST identify the source, video and rule set, and give both outcomes with their recorded detail

#### Scenario: The preceding release named no edition

- **WHEN** the preceding file gives `ofcom` a pass on a video and `ofcom-2017` fails it
- **THEN** `video_verdict_changes` MUST list the change under `ofcom-2017`

#### Scenario: The reference set or recording metadata changes

- **WHEN** an entry is added or removed, has no verdict in either release, or retains its verdict with changed detail
- **THEN** the command MUST omit that entry from `video_verdict_changes`

#### Scenario: The preceding file has another format

- **WHEN** the preceding file has a `format_version` other than the command's own, or none
- **THEN** the command MUST write no file and end with an error that names the format the
  preceding file has and the one the command reads
