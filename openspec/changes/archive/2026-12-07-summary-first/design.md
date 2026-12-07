## Context

`summary::text` printed each rule set's line, its photometric model, each failure on one line with
every measurement, the motion note and the lenient readings joined by semicolons, then the
interpretations in full, the evidence notes and the pointer to what a pass does not cover.
`run.rs` wrote a report only for `--json PATH` or `--html PATH`, and the stills pass ran only with
`--html`.

## Goals / Non-Goals

**Goals:** the answer on the first line; each fact of a shown failure a person needs to act on
stays, one per line; a pass fits one screen; the full detail is one file away without an option.

**Non-Goals:** the JSON report, the analysis and the verdicts.

A file that fails many times shows one failure per rule set and the count of the rest, so a long
film does not print hundreds of failures. seizurecheck has no order of severity between
failures, so the one shown is the earliest: `RuleSetResult::failures_in_time_order` in the report
crate sorts by exact start time and keeps the result's order, flash before pattern, for a tie.
No option prints every failure in the summary; `--json -` prints them all on standard output.

## Decisions

- The counts come from the report crate's `verdict_counts_in_words`, the words the HTML report
  opens with. `TRANSITIONS_MAKE_FLASHES`, `TimeRange::in_sentences`,
  `ViewingCondition::assumption_in_words` and `reading_the_output_url` are new in the report crate,
  so the words stay in one place (ADR 0114).
- `Check.html` is `Html::Automatic`, `Html::At(path)` or `Html::Off`. `--no-html` conflicts with
  `--html` in clap.
- `write_everything` places the reports asked for first, then the automatic report with
  `place_automatic`: the working directory, then `std::env::temp_dir()`, skipping a path that is
  the input or a placed report. Its result goes to the closure that writes standard output, so the
  summary can name the path. A failure there is a reason, not a `NoVerdict`.
- `summary::FullReport` says where the HTML report went; the path goes through `terminal::line`.
- Notices split into sentences at a full stop followed by a space and a capital letter.
- The tests run the command in a directory of its own, so the automatic report lands in the
  test's scratch space, and `seizurecheck_in` runs it in a given one.
