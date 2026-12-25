---
status: accepted
date: 2026-11-19
decision-makers: [martinfrancois]
consulted: []
informed: [Future maintainers]
---

# Resolve six Trace timing disagreements from source evidence

Narrowed by [ADR 0287](0287-the-eight-broadcast-trace-videos-keep-their-measured-failures.md),
which resolves the broadcast videos and the Ofcom pacing question this record left unresolved.

## Context and Problem Statement

[Issue 181](https://github.com/martinfrancois/seizurecheck/issues/181) asks whether transition duration
and endpoint dating are supported outside WCAG luminance. The original Trace CSVs pass six
Trace-rule videos that the recorded analysis fails. Another six videos disagree under ITU-R,
Ofcom and provisional ISO. Does primary evidence distinguish the competing readings for the
six Trace cases without borrowing that answer for the broadcast standards?

## Decision Drivers

* Preserve the original CSV expectations and literal agreement totals.
* Resolve competing endpoint readings from primary evidence and exact event traces.
* Keep broadcast applicability and additional kind-only disagreements open.
* Protect the demonstrated behavior without changing analysis versions or thresholds.

## Considered Options

* Accept the six Trace dispositions from primary evidence
* Leave all timing cases unresolved until a publisher response
* Change dating to match the original CSV passes

## Decision Outcome

Chosen option: "Accept the six Trace dispositions from primary evidence", because section 6.4.1
and Figure 8 of Jordan and Vanderheiden 2024 distinguish the first changed sample from the
preceding unchanged sample. The pinned proposal supplies the 66 ms bound. The exact cases and
independent event and area evidence are in
[the timing evidence](../research/trace-timing-evidence.md).

A two-step transition at 30 fps lasts 33.333... ms from its first changed sample. Dating it from
the preceding unchanged sample instead gives 66.666... ms, which exceeds 66 ms. Figure 8 admits
the former and excludes a three-step rise whose first-changed duration is 66.666... ms. No
rounding down is justified. The paper's explicit two-frame examples at 24 and 25 fps reinforce
this distinction. Its figure caption says 60 ms, while its body and the proposal say 66 ms;
both bounds classify these 30 fps examples identically. This is not an externally confirmed
caption correction.

Accept only the four luminance cases and two red cases named in the evidence table, under the
Trace Center 2024 proposal. This resolves their release disposition under
[ADR 0256](0256-evidence-backed-reference-acceptance.md), while retaining every original pass
and every actual fail in the disagreement ledger. It neither changes the duration interpretation
in ADR0194 nor changes a verdict. It is a project decision, not publisher adjudication.

The six broadcast videos and eighteen corresponding expectations stay unresolved. Their primary
texts do not specify the same sampled duration algorithm. Ofcom's nine-frame pacing allowance
also needs a frame-rate-specific decision. Four additional kind-only disagreements remain open.
Neither issue181 nor the release reference gate is closed by this decision.

### Consequences

* Good, because six dispositions now have evidence that distinguishes their competing readings.
* Good, because regression protection preserves the original data and the measured result separately.
* Bad, because the original CSVs still disagree and readers must consult the evidence.
* Neutral, because detector behavior, versions, pins and literal agreement totals stay unchanged.

### Confirmation

`the_six_trace_timing_dispositions_keep_their_source_event_failures` checks original CSV passes,
actual failure kinds, first failure frames and seven-transition thresholds through the public
analysis API. The existing `only_the_proposal_leaves_out_the_three_step_rise_at_30_frames_per_second` test
checks the Figure 8 two-step/three-step distinction. Since ADR 0325 every rule set but the proposal
counts the three steps. The exact overall and kind ledgers reject
stale or unlisted disagreements. Reproduce the independent event witnesses from the original
CSV rows and masks named in the evidence page before reconsidering a disposition.

## Pros and Cons of the Options

### Accept the six Trace dispositions from primary evidence

Retain first-changed dating for these six cases and record the evidence that distinguishes it
from old-sample dating. Keep their original CSV expectations.

* Good, because the decision follows a published timing illustration and reproducible source events.
* Bad, because it does not settle the separately applicable broadcast rules.

### Leave all timing cases unresolved until a publisher response

Wait for external confirmation even where the primary figure already distinguishes the readings.

* Good, because an author response could clarify the separate 60/66 ms caption discrepancy.
* Bad, because that discrepancy cannot change any of these 30 fps event decisions.

### Change dating to match the original CSV passes

Use the preceding unchanged sample as the start for these two-step transitions.

* Good, because these six literal CSV comparisons would agree.
* Bad, because Figure 8 and the explicit frame examples support the competing first-changed reading.

## More Information

Primary sources: [Jordan and Vanderheiden 2024](https://doi.org/10.1145/3694790), section 6.4.1
and Figure 8, and the
[pinned Trace proposal](https://github.com/traceRERC/pseGuidelines/blob/48d0c20f22a3333f64f444159b52c8c9eb097c71/pseGuidelines.md).
The evidence page states the precise remaining broadcast and caption questions. No standards
extract or figure is stored in the repository.
