---
status: accepted
date: 2026-11-19
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers]
---

# Retain observed turns only while their support corresponds

Narrowed by [ADR 0274](0274-read-motion-evidence-in-its-observation-frame.md): read completed motion evidence in its observation
frame and date expiry from that observation, with the existing retention durations.

## Context and Problem Statement

[Issue 137](https://github.com/martinfrancois/seizurecheck/issues/137) includes coarse diagonal
stripes whose sampled edges register a reversal at different frames. At revision
34745f0faf6e2a8cd8acc9357fdd922f56e4eafc, a 1920 by 1080 video with a 1008 by 720 patch of
45-degree stripes, period 120 pixels, moving half a pixel each way over a 60-frame cycle,
does not accumulate enough concurrent changing area. Its patch covers 35% of the frame.
The existing half-second marks expire before enough sampled boundaries register the turn.

The standards distinguish changing patterns, including oscillation, from stationary and
smoothly flowing patterns. They do not prescribe a sampled-edge memory duration. ADR 0167
and ADR 0220 already interpret that distinction through tile evidence. How should the
implementation retain a measured reversal without attributing it to replacement stripes?

## Decision Drivers

* Detect the retained diagonal witness as changing above the quarter-frame limit.
* Prevent new stripe support from inheriting an old reversal's extra lifetime.
* Preserve ordinary boundary crossings, pulse expiry and aggregate turn behavior.
* Keep the interpretation explicit and its processing cost measurable.

## Considered Options

* Retain observed turns with continuous correspondence
* Extend every turn mark to one second
* Require support to stay inside a fixed footprint
* Keep the half-second lifetime for every turn

## Decision Outcome

Chosen option: "Retain observed turns with continuous correspondence", because it detects
the witness while rejecting the reproduced attribution of a reversal to replacement stripes.

An instantaneous observation records its date, direction, sign, evidence kind and vote scope.
Only opposite observations of the same kind and scope form an eligible retained reversal.
Its observed date stays fixed. As on the legacy path, it is first readable on the following
frame. Read it while that following frame lies less than one second before the current frame,
only while the
relevant support corresponds continuously from the earlier observation through the read.
Aggregate marks and pulse evidence keep their existing half-second lifetime.
Observations and events remain independent between vote scopes. An observation in one scope
does not discard a continuously supported observation in the other. An event in one vote
scope does not replace a still-eligible event in the other. A break in a
neighbour ends neighbourhood eligibility without discarding continuously supported own-tile
evidence.

One second is an implementation interpretation, not a duration stated by a standard or a
clinical threshold. It covers the measured sampling delay of this witness. The tests do not
establish it as an optimum for all oscillations; residual cases of issue 137 remain open.
A future change needs both a missed-case witness and controls against unnecessary failures.

Correspondence compares complete stripe endpoints and polarity in both directions. Each
interval needs a unique counterpart and that counterpart needs the same unique inverse.
Use the existing endpoint tolerance and bounded two-sample carry, with its half-period guard.
A counterpart may lie outside the vote region; lookup does not enlarge that region. Check
both old and new admitted support and clear affected observations before accepting new votes.
A matching fragment cannot preserve the history of a replaced interval elsewhere in the scope.

Identical admitted intervals at the same pixel bypass the search only when their length is
at least two samples. The scanner assigns consecutive, non-overlapping intervals of alternating
polarity. Another same-polarity interval of equal length then starts at least three samples
away, outside the carry bound. Single-sample intervals do not have that guarantee and use the
full search. Real scanner output with adjacent single-sample stripes demonstrates the ambiguity.

This narrows ADR 0167 for eligible instantaneous turns. ADR 0220 still governs aggregate marks
and ADR 0239 still governs the carry bound. Range margins use the longer finite retention,
separately from the half-second counter window. The earlier opposing observation has no fixed
age bound, so the pattern boundary limitation of ADR 0157 remains.

### Consequences

* Good, because the diagonal witness has changing failures under all four pattern rule sets.
* Good, because replacement during either observation cannot inherit extra turn lifetime.
* Bad, because correspondence adds processing and per-tile state.
* Bad, because identical images cannot prove identity of an underlying physical pattern.
* Neutral, because this changes an interpretation, not the standards' area or exposure limits.

### Confirmation

Run the scanner replacement and same-pixel interval tests in `src/pattern/motion.rs`, the
oscillation tests in `tests/pattern/oscillation.rs`, and the range tests in
`tests/flash/time_range.rs`, all under `crates/seizurecheck-core`. Check exact failure spans for
replacement, boundary crossing, pulse replacement and mixed replacement. Keep fixed and
variable timestamp expiry tests at the one-second boundary. Run the complete ordinary local
checks, the harmless-footage controls and the documented benchmark before merging.

## Pros and Cons of the Options

### Retain observed turns with continuous correspondence

Keep a reversal's original date and allow extra lifetime only while its supporting intervals
correspond. Compare complete intervals, including counterparts just outside the vote region.

* Good, because the positive witness and replacement controls pass together.
* Good, because old pulse or aggregate refreshes cannot rearm a retained reversal.
* Bad, because the correspondence checks cost more than reading an aggregate timestamp.

### Extend every turn mark to one second

Read every existing tile turn for a second without recording the supporting observations.

* Good, because the change is small and detects the witness.
* Bad, because a scanner-generated replacement retains part of the tile's admission while
  replacing other intervals, so an old turn is attributed to the new support.

### Require support to stay inside a fixed footprint

Demand a bijection only among intervals inside the tile or neighbourhood that cast votes.

* Good, because it rejects replacement inside the footprint.
* Bad, because the actual diagonal witness crosses its boundary at transitions 8 to 9,
  29 to 30 and 32 to 33. Counterparts one sample outside establish continuity there.

### Keep the half-second lifetime for every turn

Leave all turn evidence on the existing counter window.

* Good, because processing cost and existing expiry behavior stay unchanged.
* Bad, because the retained diagonal witness loses concurrent changing area before enough
  sampled boundaries have registered the reversal.

## More Information

Before production cleanup, a matched pair on the same 150-frame witness and four rule sets
used CPUs 0 through 3, two build jobs and a 900 MB test limit. Test execution took 9.42 seconds
for the preceding experimental directed-turn candidate and 10.77 seconds with qualified
correspondence. Compilation is excluded. The baseline is not the default branch, and this
single pair does not establish general overhead or replace the repository benchmark.

The unoptimized lifecycle check took 23.39 seconds against 9.17 seconds in an earlier pair.
The identical-interval shortcut retains the full predicate for changed and single-sample
intervals. Removing its minimum-width guard makes the scanner ambiguity regression fail.

The repository benchmark compared the final scope-separated implementation with the default
branch at 34745f0faf6e2a8cd8acc9357fdd922f56e4eafc. All ten measurements passed the 5/4 limit
across three rounds of 30 frames. Rounded head/base ratios ranged from 102% to 121%; the largest
was the single-thread SDR-video pan, 471.3 versus 569.1 ms per frame. The four-thread pan was
211.9 versus 243.8 ms, 115%. Both builds ran on CPUs 8 through 15 while ordinary tests and
footage checks used other CPUs. The machine was shared with those checks. The starting host load average was not recorded.

All 24 clips in the retained harmless-footage set kept their previous verdicts under all six
rule sets. The recording update changes only the four pattern analysis versions on those
clips. The other 31 recorded whole-file or range entries were not remeasured in this check and
retain their previous versions. The original Trace verdicts and detailed result digests also
remain unchanged. These controls bound the measured effect; they do not qualify every clip.
