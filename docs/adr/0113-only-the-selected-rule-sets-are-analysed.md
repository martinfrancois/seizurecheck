---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Only the selected rule sets are analysed

Narrowed by [ADR 0523](0523-an-identifier-of-a-rule-set-names-the-document-and-the-rule.md): the
option is `--rule-set`, and the identifier in the example is `itu-r-bt1702`.

## Context and Problem Statement

`--standard` selects rule sets ([ADR 0106](0106-the-command-takes-one-file-and-options-for-rule-sets-viewing-and-reports.md)).
The analyser takes a list of rule sets and builds a stage per distinct set of limits, so the
work per frame grows with the selection. A rule set that was not selected must not change the
exit code. Does the command analyse every rule set and report the selected ones, or analyse only
the selected ones?

## Decision Drivers

* A rule set that was not selected must not change the exit code or a report.
* Analysis is the slowest step after decoding.
* The verdict of a rule set must not depend on which other rule sets were analysed with it.

## Considered Options

* Analyse only the selected rule sets
* Analyse every rule set and keep the selected results

## Decision Outcome

Chosen option: "Analyse only the selected rule sets", because it does less work and a rule set
that was not selected can't reach any output.

### Consequences

* Good, because `--standard itu-r-bt1702-3` runs one stage set instead of five.
* Neutral, because the core's tests show that a rule set's result does not depend on the other
  rule sets in the selection: the stages are shared only between equal limits.

### Confirmation

`a_rule_set_that_was_not_selected_does_not_change_the_exit_code` in
`crates/seizurecheck-cli/tests/cli.rs`.

## Pros and Cons of the Options

### Analyse only the selected rule sets

The command passes the selection to `Analyzer::new`.

* Good, because the unselected rule sets cost nothing.

### Analyse every rule set and keep the selected results

The command passes `RULE_SETS` and drops the results that were not asked for.

* Bad, because it spends the time of every rule set on every run.
* Bad, because a mistake in the filter could let an unselected fail reach the exit code.
