# Design

## Context

See proposal.md, "Why". `seizurecheck-decode` yields frames with exact timestamps, `seizurecheck-core`
analyses them under a list of rule sets, and `seizurecheck-report` builds the JSON and HTML reports
from an input model of its own (ADR 0061), with still frames the caller decodes (ADR 0062). The
core keeps no frames and keeps the transition count only during a failure.

## Goals / Non-Goals

**Goals:**

- No path through the command exits with 0 or 1 for a file that was not analysed in full.
- Rule sets, their names, editions, identifiers, limits, interpretations and evidence notes come
  from the core's data.
- A field the core's result gains is either mapped or left out on purpose, never lost.

**Non-Goals:**

- Counting transitions outside the core to draw the full chart.
- Options for the decoder: the stream, the backdrop and the loop tail keep their defaults.
- Packaging and release files, including FFmpeg's licence text.

## Decisions

- **Options and parsing.** clap with its own `--help` and `--version` off, identifiers from
  `RuleSetId::as_str`. Recorded in
  `docs/adr/0106-the-command-takes-one-file-and-options-for-rule-sets-viewing-and-reports.md`.
- **Exit code 2 for every unfinished run**, outputs built in memory and written last, written
  beside their destination and moved into place, removed again when a later step fails.
  Recorded in
  `docs/adr/0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md`.
- **Still frames from a second pass** over the file, checked against the first pass's
  timestamps. Recorded, with its cost, in
  `docs/adr/0108-still-frames-come-from-a-second-pass-over-the-file.md`.
- **Test inputs are animated PNG files** the tests write, with frame delays that keep the frame
  grid. Recorded in `docs/adr/0109-command-tests-write-animated-png-inputs.md`.
- **Gaps in the core's result are marked in the report**: counts for the failures only, a lower
  bound, no per-failure interpretations. Recorded in
  `docs/adr/0110-the-report-says-where-the-cores-result-is-incomplete.md`.
- **The decoder's choices are interpretations** of every verdict. Recorded in
  `docs/adr/0111-what-the-decoder-decided-is-an-interpretation-of-every-verdict.md`.
- **FFmpeg and its licence are named in `--help`.** Recorded in
  `docs/adr/0112-ffmpeg-is-named-in-the-help-with-its-licence.md`.
- **Only the selected rule sets are analysed.** Recorded in
  `docs/adr/0113-only-the-selected-rule-sets-are-analysed.md`.
- **The summary uses the report's words** for each value. Recorded in
  `docs/adr/0114-the-summary-uses-the-words-of-the-html-report.md`.
- **Modules of the command.** `arguments` reads the request, `run` holds one check from file to
  exit code, `mapping` turns the core's result into the report's model, `decoder` the decoder's
  facts into interpretations, `stills` the second pass, `summary` the text, `progress` the line
  on a terminal, and `no_verdict` the exit codes and the one error type.
- **The report schema goes to 1.2**, a minor version: every change adds a field. The photometric
  model of each verdict is one of them, so a reader sees which screen a verdict assumed.

## Risks / Trade-offs

- [The core adds a field or an enum variant that the mapping does not know] → the mapping test
  fails on a new field, a second test compares the variants the mapping knows with the core's
  source, and at run time an unknown variant is a mapping error that exits with 2.
- [The file changes between the two passes] → each still's frame must have the timestamp the
  analysis saw, or the run exits with 2.
- [A report that existed at the path is gone when a later step fails] → accepted, and stated in
  ADR 0107.
- [Frame delays of animated PNG files reach the analysis rounded to 1/100,000 s] → the tests
  write delays that keep the grid; real files with such delays are an open issue for the decoder.
