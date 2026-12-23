# Spec Delta

## ADDED Requirements

### Requirement: An archive carries the licence of the self-test's clips

The `NOTICE` that `cargo xtask dist` puts into every archive MUST hold the licence text of the Trace
Center's test media, because the program holds clips made from them and the BSD 3-Clause License asks
that a binary copy carry its notice.

#### Scenario: An archive is written

- **WHEN** `cargo xtask dist` writes the archive of any target
- **THEN** its `NOTICE` holds the text of `crates/seizurecheck-testgen/vendor/pse-test-media/LICENSE`

### Requirement: Each archive passes its self-test

`cargo xtask smoke-test --archive` MUST run the program of the archive with `--self-test` and fail
when its exit code is not 0. The release workflow MUST run this smoke test on each archive on the
platform the archive is for, and the self-test of the program that Windows extracts from the ZIP,
before anything is published.

#### Scenario: A program gives another verdict on a platform

- **WHEN** the self-test of an archive's program exits with 1
- **THEN** the smoke test fails and prints the cases the self-test lists
