# Tasks

## 1. Tests first

- [x] 1.1 `assert_refused` and `assert_unfinished` in `crates/seizurecheck-cli/tests/support/mod.rs`
      in place of one check of code 2, so each reason has a test of its code
- [x] 1.2 `an_analysis_blames_the_file_only_for_its_content`,
      `a_decoder_blames_the_file_only_for_its_content`,
      `a_file_that_is_still_being_copied_is_not_refused` and
      `the_help_the_readme_and_the_guide_list_the_same_exit_codes`

## 2. Implementation

- [x] 2.1 The cause in `crates/seizurecheck-cli/src/no_verdict.rs` and its callers
- [x] 2.2 The second reading of a refused file in `crates/seizurecheck-cli/src/run.rs`
- [x] 2.3 `cargo xtask footage` expects 2 for a refused file and reports 3 as an error

## 3. Records and docs

- [x] 3.1 ADR 0521, the notes in the records it narrows and the index
- [x] 3.2 The README, `release/README.txt`, `CONTEXT.md` and the guides
- [x] 3.3 The affected tests and `openspec validate --strict` pass

## Workflow follow-up

- Archive the change in the same pull request, then run the full `ci/run`.
