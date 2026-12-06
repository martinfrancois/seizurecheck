---
status: accepted
date: 2026-11-18
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers]
---

# Disclose the prior-transition consequence of first-member run dating

## Context and Problem Statement

[Issue 186](https://github.com/martinfrancois/seizurecheck/issues/186) records seven changes in a
burst that passes five rule sets when a preceding same-direction rise dates its first run
outside the counting second. The burst without that earlier rise fails. The public regression
in `crates/seizurecheck-core/tests/flash/slow_changes.rs` preserves the sequence.

[ADR 0157](0157-a-pixels-last-direction-expires-after-the-counting-window.md) keeps first-member
dating and expires a pixel's direction when its last transition leaves the counting window.
The existing report names that reading but not this consequence. Its evaluated lenient reading
lets a direction persist indefinitely. Counting each window from its own transitions is a
stricter alternative and is not evaluated. What can the report disclose without changing dating
or claiming a comparison the analysis did not perform?

## Decision Drivers

* Preserve the accepted counting rule and the original pass/fail controls.
* Explain the prior-transition effect in public JSON and HTML.
* Distinguish evaluated lenient readings from an uncomputed stricter reading.
* Avoid a new counting stage or a false claim about why a particular video passes.

## Considered Options

* Expand the existing interpretation summary on every report
* Add a case-specific pass-dependence flag
* Leave the explanation only on the limits page

## Decision Outcome

Chosen option: "Expand the existing interpretation summary on every report", because the
existing interpretation fields carry the disclosure through JSON and HTML, while a conditional
pass-dependence claim would require another area-qualified counting comparison.

Explain that the first change of a burst adds no run within the counting second when it
continues a run dated before that second. Name counting each second from its own transitions
as a stricter reading that is not evaluated. State that the evaluated lenient reading instead
lets a direction persist without expiring, and that case-specific dependence of a pass on the
earlier transition is not determined.

Keep the interpretation ID, applied-reading label, record and evaluated lenient-reading class.
Its existing always-listed condition stays. The explanation appears on passing and failing
reports and does not assert that the particular input contains this case. No schema or
analysis-version change is needed. This supplements ADR0157's report disclosure without changing
its run dating. A measured comparison remains separate work under
[issue 94](https://github.com/martinfrancois/seizurecheck/issues/94).

### Consequences

* Good, because a pass no longer leaves this counting consequence unexplained in the report.
* Good, because existing fields suffice without new analysis work or runtime state.
* Bad, because readers see the limitation even when the input does not exercise it.
* Neutral, because the report still cannot identify which passes would fail under the stricter reading.

### Confirmation

`a_report_discloses_first_member_run_dating_without_claiming_pass_dependence` in the CLI findings
tests checks JSON and HTML on one-frame and two-frame prior rises and on the burst without them.
The existing public-core slow-change regression and direction-expiry boundary tests retain their
verdicts. Check the actual smoke report difference before updating its digest. Core result digests
include interpretation IDs rather than summary text, so a prose change must not alter them.

## Pros and Cons of the Options

### Expand the existing interpretation summary on every report

Explain the applied rule and the uncomputed alternative in the existing always-listed note.

* Good, because JSON and HTML receive the same explanation through their current mapping.
* Bad, because the note cannot identify which passages exhibit the effect.

### Add a case-specific pass-dependence flag

Compare the accepted count with the stricter window-local count, including area and tier rules.

* Good, because the report could identify a measured dependence.
* Bad, because it requires additional analysis and exceeds this disclosure-only change.

### Leave the explanation only on the limits page

Keep the report's current brief rule statement and require readers to find issue186's row.

* Good, because no report text changes.
* Bad, because a report reader is not told that this stricter comparison is uncomputed.
