## MODIFIED Requirements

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
