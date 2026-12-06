## REMOVED Requirements

### Requirement: Compare with the preceding release

**Reason**: Its scenario "The preceding release contains digests only" kept a comparison with a
file of format 1, which no release ever published. The requirement is now "Compare with the
preceding release of the same format".

**Migration**: None. A release passes the file of the release before, in the same format.

## ADDED Requirements

### Requirement: Compare with the preceding release of the same format

When given `--previous`, the command MUST read a preceding file of its own format only. It MUST
retain the rule-set comparison of analysis versions and Trace digests in `changes`, and MUST
provide `video_verdict_changes` for Trace and real footage. Why:
`docs/adr/0318-no-compatibility-with-an-earlier-seizurecheck-before-the-first-release.md`.

#### Scenario: The same video changes verdict

- **WHEN** the same source, video key and rule set have opposite verdicts in two consecutive releases
- **THEN** `video_verdict_changes` MUST identify the source, video and rule set, and give both outcomes with their recorded detail

#### Scenario: The reference set or recording metadata changes

- **WHEN** an entry is added or removed, has no verdict in either release, or retains its verdict with changed detail
- **THEN** the command MUST omit that entry from `video_verdict_changes`

#### Scenario: The preceding file has another format

- **WHEN** the preceding file has a `format_version` other than the command's own, or none
- **THEN** the command MUST write no file and end with an error that names the format the
  preceding file has and the one the command reads
