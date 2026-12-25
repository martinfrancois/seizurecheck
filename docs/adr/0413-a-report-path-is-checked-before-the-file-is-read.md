---
status: accepted
date: 2026-12-12
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A report path is checked before the file is read

Narrowed by [ADR 0521](0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md): a
report path that takes no file ends the run with code 3.

## Context and Problem Statement

Before this change, a report path in a directory that does not exist, or one the user may not
write to, was found only after the whole analysis and the still frames, when `write_everything`
creates the side file beside the destination
([ADR 0336](0336-the-report-is-written-to-a-new-temporary-file-beside-its-destination.md)).
On a long film that throws away the analysis, and the message named the hidden side file the
user never asked for, because `tempfile` puts that file's path in its error. [The request to
check report paths before the analysis (issue 580)](https://github.com/martinfrancois/seizurecheck/issues/580)
asked for the refusal before the file is opened, with code 2 as before, and for no message to
name a `.seizurecheck-partial` file. How should the command check a report path early without
breaking the side file write of ADR 0336? This record narrows
[ADR 0107](0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md) in
when an unwritable report path is refused.

## Decision Drivers

* A report path that cannot be written ends the run before the file is read, so no analysis
  is thrown away.
* A run without a verdict leaves no report, as ADR 0107 and ADR 0336 require: opening the
  final report path early would leave a report behind when the run later fails.
* The message names the option, the report path and the reason in words, never the side file.
* The check at the end stays, because a directory can go away or lose write permission during
  the run.
* The HTML report written without being asked keeps its fallback to the directory for
  temporary files ([ADR 0356](0356-a-run-writes-the-html-report-without-being-asked.md)), so
  it is not probed.

## Considered Options

* Create the side file beside the report and drop it, before the file is read
* Open the final report files at the start
* Create missing directories for the reports
* Keep checking only when the reports are written, after the analysis

## Decision Outcome

Chosen option: "Create the side file beside the report and drop it, before the file is read",
because it makes exactly the creation the final write makes, in the report's directory, with
the permissions the final write asks for, and its failure is the final write's failure, while
dropping it removes it so no report is left behind. For `--json PATH` with a path other than
`-`, and for `--html PATH`, the run creates that side file through `side_file` and drops it,
right after refusing clashing report paths and before it opens the file to check. A failure
ends the run at once with code 2, and the message says, in words, that the directory does not
exist, or that no file can be created in it, and that nothing was checked. The final write
keeps its check and its exit code 2, and its message names the report path and the directory,
not the side file: the words for a failed creation no longer repeat the path `tempfile` adds,
and the same words serve the reason the summary gives when the automatic report is not written.

### Consequences

* Good, because a wrong report path costs no analysis, and the message is the one a user can act on.
* Good, because a run that passes the probe writes its reports exactly as before.
* Bad, because every run with a report to a file creates and removes one more file beside
  each report. A directory that watches for new files sees them, briefly.
* Neutral, because a directory that stops taking files after the probe is still caught at
  the end, with the same exit code and a message that names the report.

### Confirmation

The tests `a_report_in_a_missing_directory_is_refused_before_the_file_is_read` and
`a_report_under_a_regular_file_is_refused_before_the_file_is_read` in
`crates/seizurecheck-cli/tests/reports.rs` check, for `--json` and for `--html`, the message,
exit code 2, empty standard output and that the refusal comes before the file to check is read,
by giving a file to check that does not exist. A path under a regular file stands in for a
directory without write permission, which a run as root could write into all the same.

## Pros and Cons of the Options

### Create the side file beside the report and drop it, before the file is read

The run calls `side_file` for each report that goes to a file, which creates a new file in
the report's directory as the final write does, and drops it at once.

* Good, because the probe cannot pass where the final write fails to create the side file,
  and cannot leave a report behind.
* Good, because it reuses the creation ADR 0336 settled, permissions included.
* Bad, because it creates and removes a file beside each report on every run.

### Open the final report files at the start

The run creates or truncates each report at its destination path before reading the file,
and writes the report into it at the end.

* Good, because it also fails before the analysis.
* Bad, because a run that then fails leaves a report at the destination, which ADR 0107
  forbids and ADR 0336 exists to prevent.

### Create missing directories for the reports

The run creates the report's directory, and its parents, when they do not exist.

* Good, because a mistyped path with a missing directory would then write its report.
* Bad, because a typo would scatter new directories, and few tools create directories for an
  output file.

### Keep checking only when the reports are written, after the analysis

The run discovers an unwritable report path in `write_everything`, after the analysis and
the still frames.

* Good, because it needs no probe.
* Bad, because it throws the analysis away and, through `tempfile`'s error, names a side
  file the user never asked for.
