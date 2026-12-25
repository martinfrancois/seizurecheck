---
status: accepted
date: 2026-12-07
decision-makers: [martinfrancois, implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# A run writes the HTML report without being asked

Narrowed by [ADR 0362](0362-the-summary-is-one-aligned-line-per-rule-set-in-the-readers-order.md): the line labelled "Report" gives the path, or why there is
none, and the line labelled "Help" follows it.

Narrowed by [ADR 0606](0606-the-report-nobody-asked-for-leaves-the-summary-its-room.md): a report that
took the room of the summary is removed again, and the summary says so.

Narrowed by [ADR 0521](0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md): a
report that was asked for and can't be written ends the run with code 3.

## Context and Problem Statement

[ADR 0355](0355-the-summary-gives-the-answer-first-and-leaves-the-details-to-the-reports.md)
leaves the interpretations, the lenient readings, the evidence notes and the light model to the
reports. Until now a report was written only on request, with `--json PATH` or `--html PATH`
([ADR 0106](0106-the-command-takes-one-file-and-options-for-rule-sets-viewing-and-reports.md)),
so a user who ran `seizurecheck video.mp4` had no detail at all once the summary got shorter.

martinfrancois's direction of 2026-12-07 for
[issue 406](https://github.com/martinfrancois/seizurecheck/issues/406): the terminal prints only a
summary and the detail goes into a report file. That file is the HTML report, with the JSON report
beside it, and no new format: no Markdown, text or PDF report. A run writes the HTML report by
default, and the summary's last line gives its path. The default place must work when the video
sits in a folder the user can't write to, and a report that can't be written there must never
fail the check. An option turns the report off, and `--html PATH` still chooses the path.

Where does the report go, what happens when no place takes it, and how is it turned off? This
record narrows ADR 0106, [ADR 0027](0027-command-defaults-exit-codes-and-report.md),
[ADR 0107](0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md),
[ADR 0108](0108-still-frames-come-from-a-second-pass-over-the-file.md) and
[ADR 0335](0335-messages-printed-to-a-terminal-replace-control-characters.md).

## Decision Drivers

* A user who runs the command with no option gets the full detail, stills included, without
  knowing an option.
* A file in a folder the user can't write to, such as a mounted card or a shared archive, still
  gets its verdict and the summary says where the report went or why it was not written.
* A run never leaves a report it did not finish, as ADR 0107 and
  [ADR 0336](0336-the-report-is-written-to-a-new-temporary-file-beside-its-destination.md) say.
* A script that reads `--json -` gets the JSON report alone and no file it did not ask for.
* One format for people and one for programs: martinfrancois asked for no new format. A PDF comes
  from the browser's Print.
* Established practice before an own one
  ([dependencies](../agents/dependencies.md)).

## Considered Options

* The working directory, then the temporary directory
* Beside the video, then the temporary directory
* Only the temporary directory
* A report only on request, as before

## Decision Outcome

Chosen option: "The working directory, then the temporary directory", because it puts the report
where the user ran the command, as Lighthouse's command line does with its report, does not write
into the video's folder, which the user may not own, and still gives a report when the working
directory takes none.

Without `--html` and `--no-html`, and unless `--json -` sends the JSON report to standard output,
the run writes the HTML report as `<file name>.seizurecheck.html`, such as
`intro.mp4.seizurecheck.html`, in the working directory. It is placed after the reports the user
asked for, the same way: written to a new side file and renamed into place. A report there from an
earlier run is replaced. Where the working directory does not take it, the run tries the same name
in the temporary directory (`TMPDIR` on Unix, `TMP` or `TEMP` on Windows). There, on Unix, the
report is readable by its owner alone: that directory is often shared, and the stills show the
video. It skips a place whose
path is the file to check or a report already placed. The summary's last line names the path it
went to, through `terminal::line`, so a control character in the file's name prints as its escape;
this narrows ADR 0335, whose summary held only text the command writes.

When neither place takes it, the run keeps its verdict and its exit code, 0 or 1. The last line
says "not written, because no directory took it", with each reason, and that `--html PATH` chooses
another place. Exit code 2 stays for reports the user asked for: a report that can't be written is
"no verdict" only when it was requested, as ADR 0107 says. A missing report the user did not ask
for must not turn a fail into a run without a verdict, or a pass into one that a gate treats as an
error.

`--no-html` turns the report off and can't be given with `--html`; the last line then says so.
`--html PATH` writes the report to that path as before, and the last line gives that path.

The stills come from a second pass over the file
(ADR 0108), which now runs whenever the HTML report is written, so by default.

The HTML report is the document to print. `docs/reading-the-output.md` says how to save it as a
PDF from a browser's Print dialog;
[issue 559](https://github.com/martinfrancois/seizurecheck/issues/559) tracks how the printed
report looks.

### Consequences

* Good, because every run without options leaves the full detail one file away, and the summary
  says where.
* Good, because a video in a folder the user can't write to still gets a report.
* Bad, because a default run decodes the file a second time up to its last failure for the
  stills. ADR 0108 measured this at 3.3 s on a 30 s file whose analysis took about 86 s, less than
  the spread between runs.
* Bad, because the working directory fills with a report per checked file; `--no-html` stops it.
* Neutral, because the JSON report is unchanged and still written only on request.

### Confirmation

In `crates/seizurecheck-cli/tests/reports.rs`:
`a_run_writes_the_html_report_without_being_asked_and_names_it`,
`the_summary_names_the_path_html_chose`, `no_html_writes_no_report_and_takes_no_html`,
`json_on_standard_output_writes_no_html_report_unasked`,
`a_working_directory_that_takes_no_report_sends_it_to_the_temporary_directory` and
`a_report_no_directory_takes_keeps_the_verdict`. `cargo xtask smoke-test` checks that the release
program writes the report in its working directory.

## Pros and Cons of the Options

### The working directory, then the temporary directory

The report goes into the folder the command runs in, and into the temporary folder when that one
takes no file.

* Good, because the report lands where the user is, and the path in the summary is short.
* Good, because the video's folder is never written to without being asked.
* Bad, because a run from a folder the user can't write to sends the report to the temporary
  directory, which some systems clear.

### Beside the video, then the temporary directory

The report goes into the folder that holds the video, and into the temporary folder when that one
takes no file.

* Good, because the report sits next to what it is about.
* Bad, because it writes into folders that hold source material and may be shared or read-only,
  and a folder of videos fills with reports.

### Only the temporary directory

The report always goes into the temporary folder.

* Good, because it never fails where the system works.
* Bad, because the report is hard to find again and may be cleared before it is read.

### A report only on request, as before

No report is written unless `--json PATH` or `--html PATH` asks for it.

* Good, because nothing is written that the user did not name.
* Bad, because the short summary would leave a user without options with no detail at all, which
  martinfrancois ruled out.

## More Information

The temporary directory is Rust's `std::env::temp_dir`. The test of the fallback makes the working
directory refuse the report by holding a directory at the report's name.
