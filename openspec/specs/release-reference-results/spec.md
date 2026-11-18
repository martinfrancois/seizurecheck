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
- **AND** it MUST give psecheck's verdict for each rule set checked on that video and name the broken limits for a fail
- **AND** this MUST include the NHK/JBA results for Trace's scene-change set

#### Scenario: Recorded real footage and checked expectations

- **WHEN** a release writes its reference results
- **THEN** `real_footage` MUST copy the recorded verdicts and their recorded analysis versions, or the recorded reason there is no verdict
- **AND** a whole-file result and each time range MUST retain their separate recording keys
- **AND** `pattern_tests` MUST list each synthetic pattern test's expected pattern verdicts
- **AND** `documented_rebuilds` MUST list each rebuild's expected verdicts and the expected kind of flash for a fail

### Requirement: Compare with the preceding release

When given `--previous`, the command MUST retain the rule-set comparison of analysis versions and
Trace digests in `changes`. When the preceding release has per-video results, the command MUST
also provide `video_verdict_changes` for Trace and real footage.

#### Scenario: The same video changes verdict

- **WHEN** the same source, video key and rule set have opposite verdicts in two consecutive releases
- **THEN** `video_verdict_changes` MUST identify the source, video and rule set, and give both outcomes with their recorded detail

#### Scenario: The reference set or recording metadata changes

- **WHEN** an entry is added or removed, has no verdict in either release, or retains its verdict with changed detail
- **THEN** the command MUST omit that entry from `video_verdict_changes`

#### Scenario: The preceding release contains digests only

- **WHEN** the preceding file uses format version 1
- **THEN** the command MUST write `changes` and omit `video_verdict_changes`
