## Context

`check` in `crates/seizurecheck-cli/src/run.rs` refuses clashing report paths before it opens
the file to check, but the reports themselves are first written by `write_everything` after
the analysis and the still frames. There `written_beside` creates the side file beside each
destination through `side_file` (ADR 0336), and `cannot_write` reports the `tempfile` error,
which names the side file's path.

## Goals / Non-Goals

**Goals:** a report path whose directory takes no file ends the run before the file is read,
with exit code 2 as today; the message names the option, the report path and the reason in
words; no message names a `.seizurecheck-partial` file; the final check stays.

**Non-Goals:** creating missing directories; opening the final report files early; probing
the HTML report written without being asked, which falls back to the directory for temporary
files already (ADR 0356).

## Decisions

- `refuse_unwritable_report_paths` runs right after `refuse_clashing_report_paths` in `check`,
  before `input_file` opens the file. For `--json PATH` other than `-` and for `--html PATH`
  it calls `side_file(report, "", false)`, the same creation the final write makes, and drops
  the file, which removes it.
- A report path that names no file is refused by the probe with the same words the final
  write uses.
- `report_reason` maps the error's kind to words: a missing directory, a directory in which
  no file can be created for want of permission, and a directory that is not a directory.
  Other errors keep their words without the path `tempfile` adds (`error_words`).
- `cannot_write` and the reason for the automatic report use `report_reason`, so no message
  names the side file.
- The refusal is a `NoVerdict::before_checking`: it says that nothing was checked and that
  there is no verdict.

## Risks / Trade-offs

Every run with a report to a file creates and removes one side file beside each report. A
directory that stops taking files after the probe is still caught by the final write.
