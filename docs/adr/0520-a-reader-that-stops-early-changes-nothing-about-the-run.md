---
status: accepted
date: 2026-12-23
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A reader that stops early changes nothing about the run

Narrowed by [ADR 0606](0606-the-report-nobody-asked-for-leaves-the-summary-its-room.md): when the disk
has no room for the summary, the HTML report nobody asked for is removed, and the rest of the summary is
written.

## Context and Problem Statement

[ADR 0107](0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md) ends a
run without a verdict when standard output can't be written. A pipe whose reader has gone counts as
such a failure. So `seizurecheck video.mp4 | head -n 4` can print "cannot write to standard
output: Broken pipe", exit with 2 and remove the reports, although the check finished. It depends on
the size of the pipe: a summary that fits into it is written before `head` exits
([issue 569](https://github.com/martinfrancois/seizurecheck/issues/569)). What should a run do when
the program that reads its output stops early? This record narrows ADR 0107 for that case, and
[ADR 0418](0418-estimate-progress-across-passes.md), which shows 100% only after a successful flush.

## Decision Drivers

* A reader that stops early took what it wanted. Nothing went wrong, so no message should say so.
* Exit codes 0 and 1 are verdicts, and a script that reads the code must get the right one.
* Exit codes mean the same on Linux, macOS and Windows.
* The size of a pipe must not change the result.

## Considered Options

* No message, the reports kept and the exit code of the verdict
* End as if by the SIGPIPE signal
* Exit with 0, as ripgrep does
* A message and no verdict, as before

## Decision Outcome

Chosen option: "No message, the reports kept and the exit code of the verdict", because the check
has finished by the time anything is written to standard output, so the verdict stands whether or
not somebody reads it, and this option behaves the same on all three platforms.

* It covers the summary and the JSON report of `--json -`. `--help` and `--version` exit with 0.
* Only an error of the kind `BrokenPipe` counts. Rust programs ignore SIGPIPE, so a write to a pipe
  without a reader returns that error. On Windows the standard library of Rust 1.100.1 gives the
  same kind for `ERROR_BROKEN_PIPE` and `ERROR_NO_DATA`
  ([source](https://github.com/rust-lang/rust/blob/1.100.1/library/std/src/sys/io/error/windows.rs#L23-L29)).
* The progress line shows 100% then, as after any finished check.
* Any other failure to write standard output, such as a full disk, still takes the verdict and the
  reports away.

### Consequences

* Good, because `seizurecheck video.mp4 | head -n 1` gives the first line and nothing else.
* Good, because with `set -o pipefail` a pipeline through `head` still ends with the verdict's code.
* Bad, because a program that reads `--json -` and crashes partway has half a report while
  seizurecheck exits with 0 or 1. That program knows that it crashed, and the verdict is still the
  file's.
* Bad, because in PowerShell `seizurecheck video.mp4 | Select-Object -First 1` leaves
  `$LASTEXITCODE` as an earlier command set it
  ([its report](https://github.com/PowerShell/PowerShell/issues/19848)). seizurecheck can't change
  that, so the guide shows a form that sets it.
* Bad, because a run started with standard output closed, as by `>&-` in a shell, prints its summary or JSON
  report nowhere and still ends with the verdict's code. On Unix, Rust opens `/dev/null` in its place before
  the program starts
  ([source](https://github.com/rust-lang/rust/blob/1.100.1/library/std/src/sys/pal/unix/mod.rs#L51-L139)).
  The program can't tell that from a caller that passes `/dev/null` opened the same way to drop the output, as
  Python's `subprocess.DEVNULL` does, and that caller must get the verdict.
* Neutral, because the exit code differs from the 141 that a shell shows for `seq` or `cat`.

### Confirmation

`crates/seizurecheck-cli/tests/cli.rs`, on all three platforms:
`a_reader_that_stops_early_leaves_the_exit_code_and_the_reports` and
`a_reader_that_stops_early_leaves_the_exit_code_of_help_and_version`. On Linux
`standard_output_on_a_full_disk_takes_the_verdict_and_the_reports_away` holds the other failures.

## Pros and Cons of the Options

### No message, the reports kept and the exit code of the verdict

A failed write whose error is `BrokenPipe` counts as written.

* Good, because the exit code never depends on who reads the output.
* Good, because it needs no code for one platform.
* Bad, because the run can't tell a reader that had enough from one that crashed.

### End as if by the SIGPIPE signal

On Unix the run ends itself with SIGPIPE, which a shell shows as 141, as `seq`, `cat` and `printf`
end.

* Good, because it is what C programs on Unix do.
* Bad, because Windows has no such signal, so the code would differ there.
* Bad, because the verdict is lost although it was reached.

### Exit with 0, as ripgrep does

[ripgrep](https://github.com/BurntSushi/ripgrep/blob/496a9db8afade4e21334133af92fabff15f7cf4e/crates/core/main.rs#L47-L59)
exits with 0 when its reader has gone.

* Good, because it is quiet and the same on every platform.
* Bad, because here 0 means that every rule set passes. A video that fails would exit with 0.

### A message and no verdict, as before

The rule of ADR 0107 for every failed write.

* Good, because a script learns that its output was cut short.
* Bad, because a user who reads the first lines gets an error message and loses the reports.
