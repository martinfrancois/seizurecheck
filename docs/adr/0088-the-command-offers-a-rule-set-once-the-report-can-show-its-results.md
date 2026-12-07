---
status: "superseded by [ADR 0147](0147-the-command-offers-every-rule-set-and-a-failure-names-its-limit.md)"
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The command offers a rule set once the report can show its results

Superseded by [ADR 0147](0147-the-command-offers-every-rule-set-and-a-failure-names-its-limit.md):
the report shows every result of the NHK/JBA guideline, and the command offers all six rule sets.

## Context and Problem Statement

The core has six rule sets. The command offered every rule set of `RULE_SETS`
([ADR 0106](0106-the-command-takes-one-file-and-options-for-rule-sets-viewing-and-reports.md)),
and it gives no verdict when the core's result holds something the report has no place for
([ADR 0110](0110-the-report-says-where-the-cores-result-is-incomplete.md)).

A result under the NHK/JBA guideline holds four things the report can't show yet
([ADR 0087](0087-a-failure-names-the-limit-it-breaks-and-a-pass-through-a-tier-is-a-warning.md)):

* A failure of the relaxed tier for the strength of the flashes. The report has measurements for
  a count of transitions, a count of scene changes and a duration, and none for a luminance
  change. The core reports the area whose runs are too strong, not one strength.
* Two luminance failures over the same frames, when flashing is too strong and too fast. The
  report refuses count stretches of one kind that overlap.
* Two count limits for luminance flashes: more than 3 flashes within one second need the tier,
  and more than 5 fail. The report holds one count limit per kind.
* Scene changes and the warning for a pass through the tier. The report has a kind for each, and
  the mapping fills neither.

What does the command do with a rule set whose results the report can't show?

## Decision Drivers

* A report must not state a limit the video did not break, or leave out one it did.
* A run without `--standard` must give a verdict for the rule sets that can be reported.
* The core's list of rule sets says what the core can analyse.

## Considered Options

* Offer the rule sets whose results the report can show
* Offer every rule set and give no verdict where the report can't show a result
* Offer every rule set and report every failure as a count of transitions
* Keep the rule set out of `RULE_SETS` until the report can show it

## Decision Outcome

Chosen option: "Offer the rule sets whose results the report can show", because every run still
ends with verdicts and no report says something the analysis did not find.

* The command offers each rule set of `RULE_SETS` that has neither a relaxed tier nor a rule for
  scene changes. Today that leaves out the NHK/JBA guideline. The help lists the rule sets
  offered, a run without `--standard` checks them, and `--standard nhk-jba-2020` is refused like
  any identifier the command does not know.
* The mapping refuses a result of a rule set with a tier or a rule for scene changes, a result
  with a warning, and a failure that breaks another limit than the flash limit. So a rule set
  that reaches the mapping some other way gives no verdict instead of a wrong report.
* ADR 0106 stays in force for the rule sets the command offers.

The command offers the NHK/JBA guideline once the report shows every limit of the tier, scene
changes and the warning. A record that supersedes this one then says how.

### Consequences

* Good, because every value in a report is one the analysis measured against the limit it names.
* Bad, because nobody can check a file against the NHK/JBA guideline from the command yet. The
  library gives the verdict.
* Neutral, because one function decides both which rule sets the command offers and which rule
  sets the mapping refuses, so the two can't drift apart. The mapping's refusals of a warning
  and of a failure for another limit are checks of their own.
* Neutral, because the reference results of a release list every rule set of `RULE_SETS` with
  its pinned digest
  ([ADR 0139](0139-each-release-publishes-the-reference-set-results-from-the-pinned-digests.md)).
  They list `nhk-jba-2020`, which the released command does not offer yet.

### Confirmation

`the_command_offers_every_rule_set_but_the_nhk_jba_guideline` and
`a_result_under_the_nhk_jba_guideline_gets_no_report_yet` in `crates/seizurecheck-cli/src/mapping.rs`.
The second fails once the mapping gives a report for such a result, and its comment says what to
remove then.

## Pros and Cons of the Options

### Offer the rule sets whose results the report can show

The command filters `RULE_SETS` by what the report has a place for.

* Good, because the five other rule sets keep their verdicts, reports and exit codes.
* Bad, because the command and the core differ in the rule sets they list.

### Offer every rule set and give no verdict where the report can't show a result

The command passes all six, and a result the mapping refuses ends the run with exit code 2.

* Bad, because a run without `--standard` on a flashing video would end without a verdict for any
  rule set, although five of them have one.

### Offer every rule set and report every failure as a count of transitions

The mapping writes each failure with the transitions the core counted and the flash limit.

* Bad, because a failure for strength or duration would read "more than 3 transitions within one
  second", which the guideline allows inside the tier.
* Bad, because the warning of a pass through the tier would be lost.

### Keep the rule set out of `RULE_SETS` until the report can show it

The core exports the rule set and leaves it out of its list.

* Good, because the command needs no filter.
* Bad, because the core's tests, digests and documents take `RULE_SETS` as the rule sets the
  core has, and a caller of the library would not find the sixth in it.
