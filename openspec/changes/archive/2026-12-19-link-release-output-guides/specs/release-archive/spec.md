## ADDED Requirements

### Requirement: The archive README links the output guides

The archive's `README.txt` MUST link the guide to reading the output and the list of what a
pass does not cover at the release tag.

#### Scenario: A reader opens the README of a release

- **WHEN** `cargo xtask dist` writes the archive of version 1.2.3
- **THEN** `README.txt` links `docs/reading-the-output.md` and `docs/what-a-pass-does-not-cover.md`
  at the tag `v1.2.3`
