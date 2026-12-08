---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The summary uses the words of the HTML report

Narrowed by [ADR 0362](0362-the-summary-is-one-aligned-line-per-rule-set-in-the-readers-order.md): the summary takes brief words from the report crate, with each value
against its limit, in place of the sentences of the HTML report.

Narrowed by [ADR 0355](0355-the-summary-gives-the-answer-first-and-leaves-the-details-to-the-reports.md), which keeps the words of the HTML report in the summary but
puts each measurement of a failure on a line of its own and leaves the photometric model to the
reports.

## Context and Problem Statement

The command prints a plain-text summary of the verdicts, and the HTML report states the same
measurements, areas, times and viewing condition. The HTML report's wording was chosen with care:
a limit shows both the limit and the failing condition, "25%" against a limit of 25% never reads
as above it, and a time is never shown later than it is. Where is the summary's wording made?

## Decision Drivers

* The summary and the HTML report must say the same thing about the same failure.
* One wording to fix when a sentence is wrong.
* The report crate knows nothing about terminals.

## Considered Options

* The report crate gives each value in words, the command lays out the summary
* The report crate writes the whole summary
* The command words the summary itself

## Decision Outcome

Chosen option: "The report crate gives each value in words, the command lays out the summary",
because the values are worded once and the layout, colour and command options stay with the
command.

`Measurement::in_words`, `Area::in_words`, `Time::in_words`, `ViewingCondition::in_words` and
`FailureKind::in_words` in `seizurecheck-report` return the strings the HTML report prints. The
command's `summary` module arranges them, colours the verdict words on a terminal, and adds what
only the command knows, such as the options to state a screen.

### Consequences

* Good, because a fix to a sentence in the HTML report fixes the summary too.
* Bad, because the report crate's public interface grows by five methods.

### Confirmation

`a_summary_can_print_values_in_the_words_of_the_report` in
`crates/seizurecheck-report/tests/html.rs`, and
`a_flashing_video_fails_and_the_summary_names_the_failure` in
`crates/seizurecheck-cli/tests/cli.rs`.

## Pros and Cons of the Options

### The report crate gives each value in words, the command lays out the summary

The report crate exposes the wording of single values.

* Good, because the colour and the command's options stay out of the report crate.

### The report crate writes the whole summary

`Report::to_text` returns the summary.

* Good, because the whole summary would be tested in one crate.
* Bad, because the report crate would need to know about colour on a terminal and about the
  command's options.

### The command words the summary itself

The command formats every value on its own.

* Bad, because two wordings of one failure would drift apart.
