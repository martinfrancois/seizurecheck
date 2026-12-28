---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The command offers every rule set, and a failure names its limit

Narrowed by [ADR 0472](0472-extended-flashing-counts-small-areas-over-the-count-limit.md): the area
of an extended-flashing warning can be within the area limit it is given against.

Narrowed by [ADR 0521](0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md): a
run that can't analyse the file or write its report ends with code 3, unless the reason is what the
file holds.

Narrowed by [ADR 0523](0523-an-identifier-of-a-rule-set-names-the-document-and-the-rule.md): the
option that selects rule sets is `--rule-set`.

## Context and Problem Statement

[ADR 0088](0088-the-command-offers-a-rule-set-once-the-report-can-show-its-results.md) kept the
NHK/JBA guideline out of the command, because the report could not show four things its result
holds ([ADR 0087](0087-a-failure-names-the-limit-it-breaks-and-a-pass-through-a-tier-is-a-warning.md)):
a failure of the relaxed tier's strength, two luminance failures over the same frames, two count
limits for luminance flashes, and scene changes with the warning for a pass through the tier. The
command also gave no verdict for a file in which the pattern check found a failure or a warning,
because the mapping did not fill the pattern kinds the report already had.

How does the report show every result the core gives, so that the command can offer all six
rule sets and give a verdict on a striped video?

## Decision Drivers

* No result of the analysis may be left out of a report or shown as something else.
* A report must say which limit a failure broke, with the numbers that limit needs.
* A file the command could not fully analyse or report must still end with exit code 2
  ([ADR 0107](0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md)).
* The JSON schema only grows within a major version
  ([ADR 0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md)).

## Considered Options

* A field for the limit on each failure, a count limit per kind and effect, and split count
  stretches
* Tell the limits apart by the measurements alone
* A rule set entry per limit of the tier

## Decision Outcome

Chosen option: "A field for the limit on each failure, a count limit per kind and effect, and
split count stretches", because it shows each limit with the numbers it needs and keeps one entry
and one verdict per rule set.

* A failure has `limit`, tagged by `type`: `flash_limit`, `relaxed_flashes`, `relaxed_strength`
  with the strength limit for the content's transfer function, `relaxed_duration` with the times
  of the two transitions the duration runs between, `scene_changes`, and `pattern_area`. The
  report refuses a limit that does not fit the failure's kind.
* A failure of the tier's duration measures the duration from those two times against the tier's
  longest, exact. Its count and that of a strength failure are the entry count of the tier, one
  more than the flash limit.
* A failure has `recommendation`, true where the clause is one, as ISO 9241-391 5.3.1 is. A
  pattern failure has `pattern`, with the onset, the shortest and the longest stripe period and
  the even pixels the core gives, so a reader can see what was found.
* A warning has `area`, the largest area it is about against the limit that area is over. An
  uncounted pattern also gives the pixels the pattern check dropped for each of its two reasons.
* A count limit has `effect`: `fails`, or `relaxed_tier` for the count above which the tier
  takes over. The NHK/JBA guideline gives luminance flashes 6 with `relaxed_tier` and 10 with
  `fails`.
* While the count stretches are the failures
  ([ADR 0110](0110-the-report-says-where-the-cores-result-is-incomplete.md)), the command cuts
  failures of one kind that overlap at each start and end and gives each piece the higher count.
  Each cut is a frame time of the core.
* The report lists a rule set's flash and scene change failures, then its pattern failures. The
  command keeps a still frame source next to each failure, so stills follow the list.
* The command offers every rule set of `RULE_SETS`. A pattern finding is a verdict.
* The schema goes to 2.1, the minor step after the time range's 2.0. Every change adds a field
  or a value.

### Consequences

* Good, because a reader sees which of the tier's three limits failed and by how much.
* Good, because a striped video gets a verdict and the pattern check's findings reach the
  reports.
* Bad, because a run without `--standard` analyses six rule sets, and one that passed the five
  can now fail the NHK/JBA guideline and exit with 1.
* Neutral, because the reference results of a release, which already listed `nhk-jba-2020`
  ([ADR 0139](0139-each-release-publishes-the-reference-set-results-from-the-pinned-digests.md)),
  now match what the command offers.

### Confirmation

The tests of `crates/seizurecheck-cli/tests/findings.rs` run the command on a pass through the tier,
on a failure of each tier limit and of scene changes, on a stationary pattern and on a short
pattern.
`the_command_offers_every_rule_set` is in `crates/seizurecheck-cli/src/mapping.rs`,
`failures_of_one_kind_that_overlap_split_the_count_line` is in
`crates/seizurecheck-cli/tests/findings.rs`, and
`refuses_a_limit_that_does_not_fit_the_kind_of_failure` is in
`crates/seizurecheck-report/tests/json.rs`.

## Pros and Cons of the Options

### A field for the limit on each failure, a count limit per kind and effect, and split count stretches

Each failure names the limit it broke, each count limit says whether it fails or starts the tier,
and the command cuts overlapping count stretches of one kind.

* Good, because every limit has its own name and numbers.
* Bad, because the report checks more: a limit against a kind, two limits with one kind and
  effect.

### Tell the limits apart by the measurements alone

A count of 11 against 10 would mean the tier's flashes, a duration the tier's duration.

* Good, because the schema would not change.
* Bad, because a strength failure measures no strength, and its count of 7 against 6 is the same
  as a duration failure's, so a reader could not tell them apart.

### A rule set entry per limit of the tier

The NHK/JBA guideline would get one entry for its flash limit and one for each limit of its tier.

* Bad, because a rule set would get several verdicts, against
  [ADR 0106](0106-the-command-takes-one-file-and-options-for-rule-sets-viewing-and-reports.md).
