---
status: accepted
date: 2026-12-23
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An identifier of a rule set names the document and the rule

Narrowed by [ADR 0731](0731-an-identifier-of-a-rule-set-names-one-edition-and-never-moves.md): each
identifier names one edition as well and never stands for another. That record also has the whole
rule for the suggestion in the message about an unknown identifier.

## Context and Problem Statement

Scripts select rule sets by identifier, and programs find a verdict in the JSON report by it. The
identifiers followed no one rule: `itu-r-bt1702-3`, `trace-2024` and `nhk-jba-2020` held an edition,
`iso-9241-391` and `ofcom-annex-1` did not. A user who typed `wcag`, `ofcom` or `WCAG-2-3-1` was
refused, and the option was called `--standard`, although one of the rule sets is no standard
([issue 583](https://github.com/martinfrancois/seizurecheck/issues/583)). What does an identifier
hold, and what does the command do with one it does not know? This record narrows
[ADR 0106](0106-the-command-takes-one-file-and-options-for-rule-sets-viewing-and-reports.md) in the
name of the option and in the identifiers.

## Decision Drivers

* A script that selects a rule set keeps working when its standard gets a newer edition.
* [ADR 0010](0010-current-editions-only-one-wcag-choice.md) offers the current editions only, and
  keeps an older one selectable when a revision changes the binding limits. The identifiers need
  room for that.
* A user who knows the name of a standard gets to its identifier in one step.
* What a script selects never depends on which other rule sets exist.
* After version 1.0.0 an identifier can't change without a new major version.

## Considered Options

* The document and the rule, without the edition
* The edition in every identifier
* Short names beside the long identifiers
* The identifiers as they were

## Decision Outcome

Chosen option: "The document and the rule, without the edition", because the edition is the one
part that changes over the years, and the report already gives it in its own field. It means the
current edition, which is what most users want to be checked against.

| Before | Now |
| --- | --- |
| `wcag-2-3-1` | `wcag-2-3-1`, the number of the success criterion |
| `trace-2024` | `trace` |
| `iso-9241-391` | `iso-9241-391`, the number of the part |
| `itu-r-bt1702-3` | `itu-r-bt1702` |
| `ofcom-annex-1` | `ofcom` |
| `nhk-jba-2020` | `nhk-jba` |

* The publisher stands for the document where seizurecheck checks one document of that publisher, as
  in `trace`, `ofcom` and `nhk-jba`. A second document of theirs would add its own name after the
  publisher's, and the first would keep its identifier.

* When ADR 0010 keeps an older edition beside the current one, the older one gets an identifier with
  its edition at the end. If BT.1702-4 came with other limits, `itu-r-bt1702` would mean BT.1702-4,
  and `itu-r-bt1702-3` would select the older one. Today no rule set needs such an identifier.
* The option is `--rule-set`, after the term of the glossary and the `rule_sets` of the JSON report.
* Upper and lower case count as the same: `--rule-set WCAG-2-3-1` works. The reports always write
  lower case.
* The command refuses an unknown identifier and lists the known ones. When exactly one of them is
  part of what was typed, or holds it, the message asks "Did you mean wcag-2-3-1?". Only letters and
  digits count there, so the short name `WCAG 2.3.1` gets the same answer. The run never selects by
  such a guess.
* An empty identifier, such as after a comma at the end, has a message of its own.
* An edition that changes the limits raises the rule set's analysis version, as
  [ADR 0032](0032-tool-version-and-analysis-version-per-standard.md) says, and the report names the
  edition. A script that must not move to a newer edition unnoticed compares those.
* The rename changes what `rule_sets[].id` holds, so the major number of `schema_version` goes up
  ([ADR 0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md)).

### Consequences

* Good, because four of the six identifiers get shorter, and all six follow one rule.
* Good, because `wcag-2-3-2` can come later beside `wcag-2-3-1`.
* Bad, because the same command can check against other limits after an update, when a standard got a
  newer edition. The changelog, the edition in the report and the analysis version say so.
* Bad, because the comparison with the release before in `reference-results.json` finds rule sets by
  identifier. In the first release with the new ones, the four renamed rule sets count as new, and
  the list of changed verdicts leaves them out.

### Confirmation

`crates/seizurecheck-cli/tests/cli.rs`: the list `IDENTIFIERS`,
`an_unknown_rule_set_lists_the_known_identifiers`, `an_empty_identifier_is_refused_as_such` and
`an_identifier_is_read_in_upper_and_lower_case`.

## Pros and Cons of the Options

### The document and the rule, without the edition

The name of the document, then the number of the rule when one document has several, such as
`wcag-2-3-1`.

* Good, because a user can guess it from the name of the standard.
* Bad, because it breaks scripts that hold one of the four old identifiers.

### The edition in every identifier

Each identifier ends with the year or number of its edition: `wcag-2-3-1-2023`, `ofcom-2017`,
`iso-9241-391-2016` and so on.

* Good, because a script notices a new edition: it breaks.
* Good, because a user held to one edition by law or contract names it.
* Bad, because every new edition breaks every script, also when the limits stay the same.
* Bad, because a user has to know the edition before they can type the identifier.

### Short names beside the long identifiers

Each rule set has two names: `wcag` works as well as `wcag-2-3-1`.

* Good, because the first guess works.
* Bad, because one rule set has two names, and `wcag` becomes unclear once a second success
  criterion is checked.

### The identifiers as they were

Three identifiers name an edition, and the others don't.

* Good, because nothing breaks.
* Bad, because the first guess is refused for all six rule sets, and three identifiers must change
  when their standard gets a new edition.
