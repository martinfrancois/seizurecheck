---
status: accepted
date: 2026-11-18
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# Accept reference disagreements only on reproducible evidence

Narrowed by [ADR 0266](0266-resolve-six-trace-timing-disagreements-from-source-evidence.md),
which resolves six Trace timing dispositions while preserving the four gates and original expectations.

Narrowed by [ADR 0268](0268-resolve-two-trace-kind-disagreements-with-endpoint-controls.md),
which resolves two additional Trace kind-only dispositions with source evidence and public-API controls.

Narrowed by [ADR 0286](0286-privately-held-recordings-are-pinned-beside-the-files.md),
which keeps the file identity and linking evidence of privately held recordings beside them, outside the repository.

Narrowed by [ADR 0287](0287-the-eight-broadcast-trace-videos-keep-their-measured-failures.md),
which records a decision for the eight broadcast dispositions, so that every Trace disagreement has a decision record.

Narrowed by [ADR 0297](0297-the-native-platform-comparison-runs-after-the-repository-is-public-and-before-the-first-release.md),
under which the maintainer switches visibility after gates 1 to 3 and the emulated platform evidence, and gate 4 holds the first release.

Narrowed by [ADR 0345](0345-the-platform-comparison-covers-the-files-every-runner-can-fetch.md),
which says that the whole reference set of gate 4 is the part every runner can fetch, so the privately held recordings count on Linux x86-64 only.

Narrowed by [ADR 0347](0347-the-recordings-the-owner-holds-complete-the-broadcast-gate-for-the-first-release.md),
which says that the recordings the maintainer holds, two today, complete gate 3 for the first release, with the limits of what they show stated beside the result.

## Context and Problem Statement

[ADR 0019](0019-go-public-bar.md) requires agreement with every published Trace expectation.
The original lists contain 642 applicable video/rule-set expectations for 334 videos. Current
results agree on 607 expectations and on every applicable rule for 313 videos. Nine videos
account for eleven disagreements with demonstrable conflicts in the source data. Twelve more
account for 24 disagreements involving two-frame timing. Four additional videos agree overall
but disagree on the kind of flash. The [case ledger](../reference-set/trace-disagreements.md)
keeps these groups separate.

Literal agreement would require changing some correct measurements to fit inconsistent data.
Merely listing every difference would leave uncertain interpretations unexamined. What evidence
must resolve a disagreement before the repository becomes public?

## Decision Drivers

* Detect seizure hazards against the stated rule sets with minimal unnecessary rejection.
* Preserve original reference expectations and report literal agreement honestly.
* Resolve each disagreement with evidence, including differences in the kind of flash.
* Keep uncertain interpretations distinct from incomplete analysis and demonstrated data conflicts.
* Retain threshold, documented-broadcast and identical-platform evidence before release.

## Considered Options

* Require literal agreement with every reference answer
* Accept every documented disagreement
* Require evidence-backed resolution within four release gates

## Decision Outcome

Chosen option: "Require evidence-backed resolution within four release gates", because a
reproducible contradiction in reference data must not force an incorrect detector, and an
explanation alone does not resolve an uncertain interpretation.

This supersedes ADR 0019. All four gates must be met on the release candidate:

1. Every applicable reference expectation agrees or has an accepted, case-specific resolution.
   A demonstrable source conflict needs the unchanged original expectation, actual result,
   pinned source identity, reproducible calculation or frame/event evidence, the applicable rule
   and a regression that protects the demonstrated result. A reviewed decision must explain
   why the evidence contradicts the reference answer. Keep the difference in literal agreement
   totals and in the exact disagreement ledger. Acceptance does not claim an upstream erratum.
   An uncertain interpretation needs a source-backed decision that resolves the competing
   readings for each affected rule set, with distinguishing regression evidence, or an
   implementation correction. Naming an interpretation, tracking an issue or disclosing it in
   a report does not meet this gate. Incomplete analysis cannot stand in for a complete verdict.
2. Own generated threshold tests cover regular patterns, HDR, the NHK/JBA guideline and frame
   rates other than 30, with cases just inside and just outside each claimed numeric limit.
3. A small set of real broadcasts with a documented outcome gets the expected verdict. Record
   file identity, evidence linking each recording to the documented broadcast and what that evidence
   establishes. Rebuilds support threshold checks but do not replace broadcasts. The copyrighted
   files stay outside the repository. A whole-file failure establishes no exact match to a
   regulator's timing unless the recording's time mapping and the failing segment are verified.
4. Linux, macOS and Windows are all green, with identical verdicts on the whole reference set.
   Keep candidate revision, analysis versions and matching result fingerprints with the runs.
   A local Linux run or an older platform run does not establish this gate for the candidate.

The maintainer switches visibility after reading the evidence for all four gates. Comparison with
PEAT or Harding FPA remains optional. These gates govern acceptance; they change no rule-set
threshold, analysis version, runtime verdict or original expected result.

This also narrows [ADR 0015](0015-four-step-procedure-for-interpretations.md). At its source and
reference-comparison steps, a reference answer demonstrated inconsistent by the evidence above
cannot override the source evidence or force a value chosen only to improve agreement. Preserve
that answer and its discrepancy. The remaining source order, measurement steps and balance
against rejecting harmless footage still apply. A contested interpretation is not a demonstrated
source conflict merely because the current implementation follows an accepted ADR.

The D1 through D4 cases in the ledger meet the source-conflict criterion: nine videos, eleven
expectations, protected by the exact Trace disagreement and result-digest tests. Their resolution
is accepted for this gate. The twelve timing videos and four additional kind-only videos remain
unresolved for release acceptance. ADR 0194 continues to describe the applied reading; this record
does not adjudicate its disputed applicability. The reference gate is therefore still open.

### Consequences

* Good, because an inconsistent test answer cannot require a wrong measurement.
* Good, because original expectations and every unresolved disagreement remain visible.
* Bad, because each unresolved interpretation needs evidence beyond a green exception-ledger test.
* Neutral, because broadcast and three-platform obligations remain release blockers until verified.

### Confirmation

Use the [case ledger](../reference-set/trace-disagreements.md) to reproduce the source conflicts.
`every_trace_expectation_is_met_or_listed_as_not_met` rejects missing and stale overall
exceptions; `the_combined_sets_fail_for_the_kinds_their_lists_name` checks the kind exceptions
in `crates/seizurecheck-core/tests/flash/trace.rs`. The result digests preserve actual outcomes.
Before release, review those tests together with the case decisions and the four-gate checklist
in [Releasing](../releasing.md). Passing ledger tests alone does not settle the timing cases.

## Pros and Cons of the Options

### Require literal agreement with every reference answer

Keep ADR 0019's first gate unchanged, including reference answers contradicted by their inputs.

* Good, because agreement is simple to count.
* Bad, because an incorrect expected answer would require an incorrect detector or prevent release.

### Accept every documented disagreement

Treat a reason beside each exception as sufficient for acceptance.

* Good, because the current ledger already records reasons.
* Bad, because recording an uncertain interpretation supplies no evidence that resolves it.

### Require evidence-backed resolution within four release gates

Accept demonstrated source conflicts while retaining each original expectation, and require a
separate decision for uncertain interpretations before all four gates can pass.

* Good, because acceptance follows reproducible evidence without concealing disagreement.
* Bad, because maintainers must review case-level evidence as well as automated results.
