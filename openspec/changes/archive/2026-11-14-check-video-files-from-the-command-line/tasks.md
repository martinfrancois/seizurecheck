# Tasks

## 1. Core and report

- [x] 1.1 Test and add `RuleSetId::as_str`, `RuleSetId::is_proposal`, the default pattern viewing
      distance and `NOT_CHECKED_YET` in `seizurecheck-core`
- [x] 1.2 Test and add schema 1.2 in `seizurecheck-report`: evidence notes, the window, the lower
      bound, the scope of the counts and what seizurecheck does not check, with the HTML wording
- [x] 1.3 Regenerate the schema and the example reports
- [x] 1.4 Give the values of the report in words for the summary, and share the schema check
      with the tests of the command
- [x] 1.5 Name the photometric model of each verdict in schema 1.2 and in the HTML report

## 2. End-to-end tests

- [x] 2.1 Write `crates/seizurecheck-cli/tests/cli.rs` and `tests/reports.rs` against the built
      binary: arguments, every exit code, the summary, both reports, the fingerprint, the
      decoder's interpretations and the still frames, and see them fail on the skeleton
- [x] 2.2 Show that the animated PNG inputs decode to the samples they were written with
- [x] 2.3 Write `tests/trace.rs`: a sample of Trace's videos through the binary

## 3. The command

- [x] 3.1 Arguments, the exit codes and the one error type
- [x] 3.2 The mapping from the core's result, with the test that lists every field of it
- [x] 3.3 The decoder's interpretations, the still frames, the summary and the progress line
- [x] 3.4 Measure the speed and the memory of a run at 1920 by 1080 and 1280 by 720, and the cost
      of the second pass

## 4. Documents

- [x] 4.1 The decision records 0106 to 0114
- [x] 4.2 `docs/reading-the-output.md`, the usage in `README.md`, and the testing notes
- [x] 4.3 Run `ci/run`

## Workflow follow-up

- Archive the change in the pull request that implements it.
