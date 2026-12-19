## 1. Measurement

- [x] 1.1 Write the failing test: a harmless pan fails with a motion share, and repeating
  content along the shift is not counted as motion.
- [x] 1.2 Measure the motion share in the bands of a failing frame.
- [x] 1.3 Keep it in the balanced transitions of a failure.

## 2. Reports

- [x] 2.1 Write the failing test: the share is a share of transitions, not of the failing area,
  in the JSON and the HTML words, where repeated transitions on the same pixels would give a
  different percentage from an area share.
- [x] 2.2 Map it into the JSON report with its reading.
- [x] 2.3 Print it in the summary and the HTML report.

## 3. Checks

- [x] 3.1 Keep the pinned balance numbers.
- [x] 3.2 Check the JSON and HTML report tests.
- [x] 3.3 Validate the active OpenSpec change with `openspec validate <change> --strict`.

## Workflow follow-up

- Archive this change in the same pull request after the tracked tasks pass.
- Run the full `ci/run` on the archived final tree before merge.
