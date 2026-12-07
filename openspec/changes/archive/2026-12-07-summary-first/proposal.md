## Why

The summary on standard output buried the answer. On the README's demo clips it took 71 lines for
a pass and 121 for a fail, with lines up to 1,069 characters, and no line said how many rule sets
fail or what the exit code is
([issue 406](https://github.com/martinfrancois/seizurecheck/issues/406)). martinfrancois directed
that the terminal print only a summary and the detail go into a report file, the HTML report,
written without being asked.

## What Changes

- The summary's first line gives the counts of failing and passing rule sets and the exit code.
  A time range follows it, one sentence per line.
- Under a rule set each failure shown has its kind, time span and clause on one line and each
  limit, measurement, area, pattern finding and recommendation on a line of its own. The motion
  note takes two lines under the failure.
- The verdict line of a rule set that fails gives its number of failures. The summary shows its
  first failure in time and says how many more the reports hold.
- One sentence says that two transitions make one flash; the HTML report gives it too.
- The viewing condition: what was assumed and how to state another, or what was stated.
- The list of interpretations, the lenient readings, the readings not evaluated, the evidence
  notes and the photometric model leave the summary; the reports keep them. One line counts the
  interpretations.
- Notices about the file and warnings print one sentence per line.
- The summary ends with the links to what a pass does not cover and to
  `docs/reading-the-output.md`, and the path of the HTML report.
- A run writes the HTML report without being asked, as `<file name>.seizurecheck.html` in the
  working directory, or else in the temporary directory, unless `--json -` or the new
  `--no-html` is given. When neither directory takes it the verdict and the exit code stand.
- The HTML report's time range note says "seizurecheck read from" in place of "as if the file
  began at".

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: the summary's content and order, the viewing condition lines, the motion note,
  the time range lines, the default HTML report and `--no-html`.
- `report`: the time range note and the sentence on what a flash is.

## Impact

`crates/seizurecheck-cli/src/summary.rs`, `run.rs` and `arguments.rs`; `view.rs`, `mod.rs`,
`lib.rs` and the template of `seizurecheck-report`; the tests in `crates/seizurecheck-cli/tests`
and `crates/seizurecheck-report/tests/html.rs`; `xtask/src/smoke.rs`; ADR 0355 and ADR 0356 with
notes in the ADRs they narrow; `docs/reading-the-output.md`, `README.md`, `release/README.txt`
and `docs/README.md`. The JSON report and the analysis do not change.
