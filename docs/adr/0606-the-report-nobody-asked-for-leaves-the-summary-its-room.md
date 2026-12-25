---
status: accepted
date: 2026-12-25
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The report nobody asked for leaves the summary its room

## Context and Problem Statement

A run writes the HTML report without being asked
([ADR 0356](0356-a-run-writes-the-html-report-without-being-asked.md)), and then the summary, which
says where the report is. When standard output goes to a file on the same disk, as in a script that
keeps a log, the report can take the last block. The summary then finds no room, and the run ends with
exit code 3 and no verdict ([issue 1004](https://github.com/martinfrancois/seizurecheck/issues/1004)).
ADR 0356 says that this report never costs the verdict.

[ADR 0520](0520-a-reader-that-stops-early-changes-nothing-about-the-run.md) lets every failure to
write standard output other than a reader that has gone take the verdict and the reports away. What
happens when the report nobody asked for is the reason for the failure?

## Decision Drivers

* A report nobody asked for never costs the verdict.
* The file holds one whole summary, and its last word about the report is true.
* Other programs may write to the same file at any time. The run loses none of their lines.
* A report that was asked for is not given up without a word.

## Considered Options

* Remove the report and write the rest of the summary
* Take the started summary back out of the file and write it again
* Move the report to the temporary directory
* Write the summary before the report

## Decision Outcome

Chosen option: "Remove the report and write the rest of the summary", because the file only ever grows,
so nothing another program wrote there can be lost.

* It happens when standard output is a regular file, the disk or the user's share of it has no room
  left, and the run placed an HTML report it was not asked for. The run counts the bytes of the summary
  that are written, removes the report and makes the summary again without it.
* When the new summary starts with the bytes already written, the rest of it follows them. The value
  labelled "Report" then says that the report was removed again, as its disk has no room for it and the
  summary.
* Otherwise what is written already tells of the report, as with its path or with a note that points at
  it. The rest of the first summary follows then, and after it one more value labelled "Report" with the
  same words. A warning on standard error says so too.
* When the rest finds no room either, or the report can't be removed, the run ends with exit code 3.
* The run doesn't compare the disks. A report on another disk is removed too, which makes no room, so the
  run ends with exit code 3 as before.
* A report that was asked for stays a reason for exit code 3. So does the JSON report on standard
  output, which comes without an HTML report nobody asked for.

### Consequences

* Good, because a check whose output goes to a log on a nearly full disk keeps its verdict.
* Good, because it is the same for a file opened only to append, on every platform.
* Bad, because the report is lost, although the temporary directory may have had room for it.
* Bad, because the summary can name a report that is gone, and only a line after it says so.
* Bad, because a run with exit code 3 can leave a complete summary in the file: when another program
  takes the new room just before the value that says the report was removed.
* Bad, because a file opened only to read now fails as standard output. Rust's own standard output
  drops such a write without a word.
* Bad, because another program can write between the two parts of the summary, as it can between any two
  writes to one file.

### Confirmation

`a_report_nobody_asked_for_leaves_the_summary_its_room` in `crates/seizurecheck-cli/tests/full_disk.rs`
runs the program on a small file system where the report takes the last block. None of the summary fits,
its first 100 bytes, or all but its last 10, in a file opened to write or to append. A report that was
asked for ends the run with code 3. `a_full_disk_gives_the_bytes_it_took_and_another_failure_is_an_error`
in `crates/seizurecheck-cli/src/summary_file.rs` holds the count on every platform.

## Pros and Cons of the Options

### Remove the report and write the rest of the summary

Nothing that is written is changed. The rest follows it.

* Good, because the run does not have to know who else writes to the file.
* Bad, because the start can already name the report, which then needs one more line.

### Take the started summary back out of the file and write it again

The file is cut to the length it had before the summary, and a summary without the report is written.

* Good, because the summary is the same as when no directory took the report.
* Bad, because another program can append a line between the look at the end of the file and the cut, and
  the cut then removes that line.
* Bad, because on Windows a file opened only to append can't be cut.

### Move the report to the temporary directory

As when the working directory takes no report.

* Good, because the report stays when that directory lies on another disk.
* Bad, because it often lies on the same one, and copying a report of some gigabytes there can fill it
  for nothing.

### Write the summary before the report

The report is placed after the summary was written.

* Good, because the report never takes the room of the summary.
* Bad, because the summary says where the report is, which is known only once it is there.

## More Information

* Look at this again when the summary no longer names the report, or when a run may leave the report
  out before it writes it.
