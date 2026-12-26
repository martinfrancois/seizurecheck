---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A run that does not finish its check exits with 2 and writes no report

Narrowed by [ADR 0336](0336-the-report-is-written-to-a-new-temporary-file-beside-its-destination.md),
which creates the side file new under a name with a random part and checks the second report's
path against the first report in place.

Narrowed by [ADR 0356](0356-a-run-writes-the-html-report-without-being-asked.md): an HTML report the user did not ask for that no directory takes
gives no exit code 2; the run keeps its verdict and the summary says why.

Narrowed by [ADR 0413](0413-a-report-path-is-checked-before-the-file-is-read.md), which also
refuses, before reading anything, a report path whose directory takes no side file.

Narrowed by [ADR 0520](0520-a-reader-that-stops-early-changes-nothing-about-the-run.md): a reader
that stops reading standard output early leaves the verdict and the reports as they are.

Narrowed by [ADR 0521](0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md):
only a refused file exits with 2, and every other run without a verdict with 3.

Narrowed by [ADR 0503](0503-the-analysis-starts-beside-the-first-fingerprint.md): where the file fits
into the memory, its blocks are hashed first and its fingerprint is taken beside the analysis.

## Context and Problem Statement

[ADR 0027](0027-command-defaults-exit-codes-and-report.md) gives exit code 2 to "no verdict".
A script reads 0 as a pass, so the worst mistake the command can make is to exit with 0, or with
1, for a file it did not analyse in full. Errors can come from many places: the file system, the
decoder, the analysis, the mapping into the report, writing the reports, writing to standard
output, and a mistake in seizurecheck itself. Which cases end with 2, and what may the run leave
behind?

## Decision Drivers

* No path through the command may exit with 0 or 1 unless every frame was analysed and every
  output asked for was written.
* A report on disk must never contradict the exit code.
* A user who mistypes an option must not lose a file.

## Considered Options

* One error type that always exits with 2, outputs built in memory and written last
* Write each output as soon as it is ready
* Let the operating system's exit code of a panic stand

## Decision Outcome

Chosen option: "One error type that always exits with 2, outputs built in memory and written
last", because it makes 0 and 1 reachable from one place only, after the last write succeeded.

* Every failure is a `NoVerdict`, and `run::main` turns every `NoVerdict` into 2. Among them: a
  file that is missing, unreadable or not a video; a decoder error at any frame; a format the
  analysis refuses; a file with fewer than two frames, which a still image is; a result the
  report has no place for; a report that is inconsistent or can't be written; standard output
  that can't be written; a file whose bytes changed between the first reading and the last.
* A panic is caught in `main` and ends the run with 2.
* The summary, the JSON report and the HTML page are built in memory. Only then are the report
  files written, each beside its destination as a hidden `.<name>.seizurecheck-partial` file, and
  moved into place when all are complete. Then standard output is written. A failure at any of
  these steps removes the files this run wrote.
* Before reading anything, the run refuses a report path that names the file to check, or one
  path for both reports, also when one of the two spells the path with `.`, `..` or a link. Two
  spellings that differ only in case on a file system that ignores case are caught later, when
  the second report can't be moved into place, which also ends with 2.
* The file is read once for its fingerprint, again for the analysis, and for `--html` a third
  time for the still frames. After the last reading its fingerprint is taken again, and a
  different one gives exit code 2, so the verdict, the fingerprint and the stills come from the
  same bytes.
* A report that was at a path before the run stays when the run ends with 2 before it replaced
  it. The run removes only files it wrote, so a script must read the exit code, not look for the
  file.

### Consequences

* Good, because exit codes 0 and 1 come from one expression at the end of `run::check`.
* Good, because a script that sees 2 finds no report from this run, and one that sees 0 or 1
  finds every report it asked for.
* Bad, because a report that existed at the path before is gone when a later step of the run
  fails after it was replaced.
* Neutral, because the reports are held in memory until the end; the HTML page of a long video
  with many failures holds up to two still frames of at most 960 pixels per failure, and a marked picture of that
  size for up to three failures of each rule set.

### Confirmation

`crates/seizurecheck-cli/tests/cli.rs`: `a_missing_file_gets_no_verdict`,
`a_file_that_is_not_a_video_gets_no_verdict`, `a_file_damaged_in_its_last_frame_gets_no_verdict`,
`a_colour_without_a_reading_gets_no_verdict`, `a_still_image_gets_no_verdict`,
`a_report_that_cannot_be_written_takes_the_verdict_away`,
`a_report_already_in_place_is_removed_when_a_later_one_fails`, the unit test
`a_panic_ends_the_run_with_code_2` in `crates/seizurecheck-cli/src/main.rs`, and
`a_change_after_the_fingerprint_is_noticed_at_the_last_look` in
`crates/seizurecheck-cli/src/fingerprint.rs`.

## Pros and Cons of the Options

### One error type that always exits with 2, outputs built in memory and written last

Each step returns `Result<_, NoVerdict>`, and the outputs are written in one function at the end.

* Good, because a new failure path can't pick another exit code by accident.
* Bad, because the HTML page and the stills are in memory together.

### Write each output as soon as it is ready

The JSON report is written once built, then the stills are read and the HTML page is written.

* Good, because less is held in memory.
* Bad, because a failure in the second pass for the stills would leave a JSON report of a run
  that exits with 2.

### Let the operating system's exit code of a panic stand

Rust exits with code 101 after a panic in the main thread.

* Good, because it needs no code.
* Bad, because 101 is outside the documented codes, and a script that tests for "not 1" would
  read it as a pass.
