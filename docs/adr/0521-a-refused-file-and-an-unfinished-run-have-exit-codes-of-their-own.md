---
status: accepted
date: 2026-12-23
decision-makers: [martinfrancois, "implementing coding agent, for which reason gets which code and for reading a refused file again"]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# A refused file and an unfinished run have exit codes of their own

## Context and Problem Statement

[ADR 0027](0027-command-defaults-exit-codes-and-report.md) and
[ADR 0107](0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md) gave
exit code 2 to every run without a verdict. A quality control system that sorts files by the code
sends a damaged file back to its supplier. A wrong option, a report that can't be written or a lack
of memory needs an engineer or another try. With one code the system has to read the English text on
standard error to tell them apart
([issue 410](https://github.com/martinfrancois/seizurecheck/issues/410)). Which codes does a run
without a verdict get, and which reason gets which code?

This record narrows ADR 0027, ADR 0107 and
[ADR 0106](0106-the-command-takes-one-file-and-options-for-rule-sets-viewing-and-reports.md) in the
code. Where another record gives code 2 to one of the reasons listed under code 3 below, the code is
3 now.

## Decision Drivers

* A program must be able to act on the code alone, without reading a message.
* A sound file must never be sent back because of a problem on the machine that checks it.
* A code outside 0 and 1 must never be read as a verdict.
* The codes stay for years once version 1.0.0 is out, so there are as few as a program needs.

## Considered Options

* Two codes: 2 for a refused file, 3 for a run that could not finish
* Keep 2 for both and document that the message says which
* Two codes, and a small JSON with a stable reason on code 2
* The codes of `sysexits.h`

## Decision Outcome

Chosen option: "Two codes: 2 for a refused file, 3 for a run that could not finish", because there
are two things a program can do next, and each code asks for one of them. martinfrancois chose it on
2026-12-23.

The question that sorts a reason is: does what is in the file make this check impossible on every
machine? If so, the file is refused. The part to check counts: a file damaged after the range of
`--to` gets a verdict.

| Code | Reasons |
| --- | --- |
| 2, a refused file | damage at any frame, no video, a format, codec, layout or colour that seizurecheck does not read, a crop or turn that players apply differently, fewer than two frames |
| 3, an unfinished run | a mistake in the arguments, a time range or timecode the file does not have, a path that names no regular file, one that can't be read or one whose name is not valid Unicode, a disk that fails during the run, a file that changes during the run, too little memory, an output that can't be written, an internal error |

* A file that is still being copied reads like a damaged one. So before the run refuses a file, it
  takes the fingerprint again. If the bytes changed, the run ends with 3 and says so.
* The decoder tells a failed read and a failed memory allocation from damage where FFmpeg hands on
  the error of the operating system. Those get 3.
* The crate that defines an error says whether it is about the file's content, in a match that names
  every error. A new one does not compile until somebody has sorted it.
* After 2 or 3, standard output never holds a complete report. It is empty, or holds the start of one
  when writing failed partway.
* When the still frames of the report can't be read again although the analysis read every frame, the
  code is 3. The same holds for the second measurement of a video on another display.

### Consequences

* Good, because a program sends a file back on 2 and calls for help on 3.
* Good, because scripts that treat every code above 1 as "no verdict" keep working.
* Bad, because a script that tests for exactly 2 misses the unfinished runs. The release notes say
  so, as a breaking change.
* Bad, because a refused file is read once more in full, which takes as long as its first
  fingerprint.
* Bad, because some failures inside FFmpeg reach seizurecheck only as a line of its log, which looks
  like damage, so a failed memory allocation there can end with 2. The estimate of
  [ADR 0337](0337-the-command-refuses-an-analysis-that-needs-more-memory-than-is-available.md) makes
  it unlikely.
* Bad, because a failed read while FFmpeg identifies the format can't be told from a file that is
  cut short, so it ends with 2 when the second fingerprint succeeds. After that step seizurecheck
  asks FFmpeg's file reader whether a read failed.
* Bad, because seizurecheck's own reading of the picture times in an MPEG transport or program stream
  takes a failed read for a missing time, so a check that needs that time can end with 2.
* Bad, because a damaged size in a file can make FFmpeg ask for more memory than there can be. That
  run ends with 3 every time, and somebody has to look at it.
* Neutral, because other command-line tools often use 2 for a mistake in the arguments. Here 2 kept
  its meaning for files, which is what pipelines already test.

### Confirmation

`crates/seizurecheck-cli/tests/`: `assert_refused` checks code 2 and `assert_unfinished` code 3 for
each reason. `an_analysis_blames_the_file_only_for_its_content` and
`a_decoder_blames_the_file_only_for_its_content` in `crates/seizurecheck-cli/src/no_verdict.rs` sort
the errors of the analysis and of the decoder,
`a_file_that_is_still_being_copied_is_not_refused` in `crates/seizurecheck-cli/src/run.rs` holds the
second reading, and `every_text_about_the_exit_codes_lists_the_same` in
`crates/seizurecheck-cli/tests/readme.rs` holds the lists of codes together.

## Pros and Cons of the Options

### Two codes: 2 for a refused file, 3 for a run that could not finish

Code 2 keeps the reasons that lie in the file, and all others move to 3.

* Good, because each code asks for one action.
* Good, because small numbers behave the same in a Unix shell, `cmd` and PowerShell.
* Good, because other validators separate the two as well. veraPDF exits with 7 for a file it can't
  parse and with 2 for wrong parameters
  ([its list](https://github.com/veraPDF/veraPDF-apps/blob/4f9b54a769358c6eddb2d36aa06517d5f06a0532/cli/src/main/java/org/verapdf/cli/CliConstants.java#L63-L87)).
* Bad, because it changes what an existing code covers.

### Keep 2 for both and document that the message says which

The state before this record.

* Good, because nothing breaks.
* Bad, because the text on standard error is no stable interface.

### Two codes, and a small JSON with a stable reason on code 2

As chosen, and with `--json` the run also writes why the file is refused and where.

* Good, because a program could tell damage from an unsupported format.
* Bad, because the reasons would need stable names before anybody has asked for them. It can still
  be added later without breaking anything.

### The codes of `sysexits.h`

The codes 64 to 78 of the BSD header, such as 64 for wrong usage, 65 for bad input data and 74 for
an input or output error.

* Good, because the names exist already.
* Bad, because few tools follow them, they mean nothing on Windows, and a pipeline would have to
  list ten codes to learn the one thing it asks.
