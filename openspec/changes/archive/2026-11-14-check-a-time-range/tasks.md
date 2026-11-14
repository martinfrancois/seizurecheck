# Tasks

## 1. Core

- [x] 1.1 Test that a range gets exactly what the frames it read get as a video of their own, at
      seven frame rates, for ranges before, inside and after each failure, then add `TimeRange`,
      `Margins` and `Analyzer::offer`
- [x] 1.2 Test the margins of each rule set, the frames read and the synchrony gate past the end

## 2. Report

- [x] 2.1 Test and add `time_range` and the optional duration in schema 2.0, and the HTML wording
- [x] 2.2 Regenerate the schema and the example reports

## 3. The command

- [x] 3.1 Test and add `--from` and `--to`, the summary's first line and the cases of exit code 2

## 4. Real footage

- [x] 4.1 Test and add time ranges in the list, `--whole-file` and `--jobs`
- [x] 4.2 Give the long files their ranges, compare each range with the whole file, record both
      where they differ, and record the results again
- [x] 4.3 Time the recorded run before and after

## 5. Documents

- [x] 5.1 The decision records 0153 to 0155 and the glossary
- [x] 5.2 `docs/reading-the-output.md`, `README.md` and `docs/reference-set/real-footage.md`
- [x] 5.3 Run `ci/run`

## Workflow follow-up

- Archive the change in the pull request that implements it.
