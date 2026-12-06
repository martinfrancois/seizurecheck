---
status: accepted
date: 2026-11-18
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers]
---

# Report the retained WCAG red trajectory limits

Narrowed by [ADR 0280](0280-count-synchronized-single-channel-red-excursions.md), which adds a separate count for synchronized single-channel excursions.
Narrowed by [ADR 0291](0291-wcag-red-transitions-run-between-turning-points-of-the-red-share.md), which counts red transitions between turning points of the red share and settles the trajectory decision for paths whose share turns only at the two colours that lie farthest apart.

## Context and Problem Statement

[Issue 181](https://github.com/martinfrancois/seizurecheck/issues/181) remains open for red trajectories
after [ADR 0235](0235-wcag-luminance-transitions-follow-adjacent-extrema.md) removed the WCAG
luminance duration cap. In `flash/red.rs`, a qualifying pair has exactly one saturated-red
endpoint. Entering red and leaving red supply its opposing directions. Comparisons use the
existing 66 ms history. The result names the duration interpretation, but does not explain
the endpoint restriction or the uncomputed alternative. What can the report state accurately
while a replacement trajectory policy remains unresolved?

## Decision Drivers

* The selected primary text takes precedence over borrowed implementation rules.
* A result must explain the reading actually computed, including the limits of a pass.
* Replacing a two-dimensional colour path with a scalar must not silently discard comparisons.
* [ADR 0015](0015-every-interpretation-is-decided-by-a-four-step-procedure.md) still requires
  source selection and, where needed, reference-set comparisons before adopting a new reading.

## Considered Options

* Disclose the retained detector and leave the trajectory decision open
* Replace colour trajectories with scalar extrema
* Retain one endpoint selected by distance or saturation changes
* Retain all candidate endpoints or a geometric envelope

## Decision Outcome

Chosen option: "Disclose the retained detector and leave the trajectory decision open", because
the available evidence establishes a reporting omission but does not select a bounded
two-dimensional turning-point policy. This is a reporting decision, not a finding that the
current red detector implements WCAG's full definition.

Expand the existing WCAG-only `red-transition-within-66-ms` note. State that the duration is
borrowed, that the detector requires exactly one saturated-red endpoint, that direction follows
entering or leaving red, and that a duration-independent colour-path reading is not evaluated.
Keep its identifier, applied reading and second-transition-stage classification. Do not add
a claim about which failures disappear or which passes fail under that uncomputed reading.

No detector, threshold, event time or other rule set changes. WCAG stays at analysis version 12;
the existing result digests remain valid because they include interpretation IDs, not prose.
This record supplements ADR 0235 and ADR 0048 without superseding their detector decisions.
Issue 181 remains open.

### Consequences

* Good, because both a pass and a failure explain the retained red restrictions.
* Bad, because slow red transitions remain outside the implementation's coverage.
* Bad, because the report cannot yet give an alternative verdict for a general colour path.

### Confirmation

Run the public Analyzer regression
`analyzer::wcag_red_results_disclose_the_retained_trajectory_limits` in the `flash` integration
test. It checks a pass, a red-only failure, the decision link and absence of the WCAG note on
other rule sets. The existing interpretation-list tests check identifier stability. No
published reference expectation changes with this reporting decision.

## Pros and Cons of the Options

### Disclose the retained detector and leave the trajectory decision open

Use the existing WCAG interpretation note to explain what the detector does and has not evaluated.

* Good, because it repairs the report without presenting an unsupported trajectory algorithm as settled.
* Bad, because it leaves the substantive red detection gap open.

### Replace colour trajectories with scalar extrema

Project colour onto luminance, red share, one chromaticity axis or distance from a fixed anchor,
then reuse the WCAG luminance extrema tracker.

* Good, because scalar extrema need constant state per pixel.
* Bad, because a projection does not preserve pairwise chromaticity distances. Equal luminance
  does not imply equal chromaticity. Equal distance from an anchor does not imply equal colour.
  A path around that anchor can change colour while the projected value remains constant.
* Bad, because neither the selected threshold nor the source order selects a projection axis.

### Retain one endpoint selected by distance or saturation changes

Keep the point furthest from the previous opposing state, the last point of a saturation phase,
or a new anchor each time the critical distance is crossed.

* Good, because each approach has bounded storage and compares real endpoint chromaticities.
* Bad, because the point furthest from the old state need not be the point furthest from the
  next state. The concrete example below defeats that selection.
* Bad, because resetting at the saturation boundary discards the part of an excursion before
  or after that crossing. Resetting at every distance threshold subdivides an excursion before
  an opposing change has been established. Keeping only the last point discards earlier
  excursions when a path doubles back within the same saturation phase.

### Retain all candidate endpoints or a geometric envelope

Keep all past eligible colours, or a convex hull for future farthest-distance queries, and
query the exact chromaticity distance.

* Good, because an exact hull preserves the maximum distance to its enclosed set.
* Bad, because an arbitrary path has no fixed small bound on hull vertices. Keeping every
  input colour has a finite code-space bound but is not a practical per-pixel history budget.
* Bad, because distances alone do not decide temporal adjacency, a reversal or when an old
  candidate expires. Reusing an old red endpoint during later unrelated colour motion would
  not establish a new opposing excursion. A hull does not supply that missing rule.

## More Information

### Primary text and source order

The [WCAG 2.2 threshold definition, Notes 2 and 3](https://www.w3.org/TR/2024/REC-WCAG22-20241212/#dfn-general-flash-and-red-flash-thresholds)
includes colour in its neighbouring-extrema description and supplies the saturated-red
endpoint and chromaticity-distance tests. It states no numeric transition-duration cap.
Those facts favour duration-independent endpoint comparisons. They do not define a unique
ordering or turning point for a curved path through two chromaticity dimensions. The absence
of a cap alone does not make every pair of distant historical colours opposing changes.

Under ADR 0015 step 1, another standard's number for the same quantity comes first. The
[Trace proposal, Red transition and Qualifying duration](https://github.com/traceRERC/pseGuidelines/blob/main/pseGuidelines.md)
explicitly imposes 66 ms and permits successive colour states to differ. It is a proposal,
not an adopted standard that overrides WCAG, and supplies no duration-independent path rule.
The earlier duration research and [flash measurement research](../research/flash-measurement-details.md)
do not identify another standard that selects such a rule.

Next come Trace's published expected results. The repository's
[Trace comparison ledger](../research/trace-test-media.md) records existing disagreements,
including `broadcast_30fps_01/f006l034`. They remain disagreements. They are not permission
to relabel expected passes, and simple alternating endpoint clips do not distinguish the
curved-path policies above.

For the next source level, the [EA IRIS source](https://github.com/electronicarts/IRIS) uses
scalar frame-mean accumulation in `Flash.cpp::CheckTransition`; it does not establish the
required per-pixel two-dimensional policy. Topaloglu's
[Luma paper](https://web.archive.org/web/20240218211449/https://www.includia.com/luma-paper.pdf),
pages 2 to 4, equations 4 to 7 and its extrema discussion, uses the older scalar red measure. That
algorithm cannot be substituted for the current chromaticity metric merely because both call
their events red transitions. The bounded source review has not found a published rule that
decides between these candidate policies. This is not proof that no such publication exists.

Steps 2 and 3 of ADR 0015 have not been completed for candidate multidimensional detectors.
Before changing the detector, define their reversal and expiry rules precisely, compare their
verdicts on Trace's unchanged expectations, authenticated broadcast failures and harmless
footage, and record every disagreement. Select the strictest candidate that gets the reference
set right if one exists. This reporting change neither waives those steps nor claims to finish
step 4's per-video counterfactual comparison. It exposes the uncomputed reading now.

### A counterexample to the furthest-endpoint shortcut

These are synthetic 8-bit sRGB colours. Linearise sRGB and use the BT.709 XYZ coefficients
to compute CIE 1976 u', v'. Values below are rounded numerical calculations, not a measurement
of a video or a replacement for the detector's exact arithmetic.

| State | RGB | u' | v' | Saturated red |
| --- | --- | --- | --- | --- |
| C0 | 0, 0, 32 | 0.175456 | 0.157910 | no |
| R1 | 96, 32, 0 | 0.360037 | 0.533922 | yes |
| R2 | 128, 0, 64 | 0.392757 | 0.445953 | yes |
| C1 | 160, 192, 0 | 0.182267 | 0.555537 | no |

The distances from C0 to R1 and R2 are 0.418874 and 0.360817. A tracker retaining only
the furthest red point keeps R1. But the distances from C1 to R1 and R2 are 0.179080 and
0.237308. Only the discarded point exceeds 0.2 against C1. This defeats a single furthest
endpoint as a lossless summary of the path C0, R1, R2, C1. It does not itself decide whether
the path contains two opposing qualifying transitions; that is the unresolved interpretation.

Keeping only the last red point fails the complementary comparison. Use C2 with RGB
96, 16, 112, chromaticity 0.274984, 0.314062 and red share 0.411605. Its distances to R1 and
R2 are 0.235739 and 0.176822. On the path C0, R1, R2, C2, keeping only R2 loses the only
red endpoint more than 0.2 from C2. Neither selection preserves all eligible distances.

### Slow paths and the reference conflict

A 3.75 Hz triangle has a half-cycle of about 133 ms. Duration alone cannot exclude its
endpoint changes under WCAG. A red test must specify actual colours, saturation, interpolation,
area and a qualifying endpoint distance. The frequency alone proves no red failure. A
straight path between two qualifying endpoints is the simplest future regression; it does
not validate a design on curved paths.

A 750 ms rise followed by three complete flashes contributes seven changes if that rise is
a qualifying red excursion and all seven event times fall within one second. It contributes
only six if the rise is excluded. The rise duration itself does not determine that window;
event dating and the supplied frame times matter. A future replacement must also preserve
preceding context for range analysis and remain stable when unchanged frames are repeated.

Trace's own explicit duration rule can legitimately produce a different result for a slow
path. Published WCAG-labelled expected results that disagree with WCAG endpoint counting
remain documented conflicts. A future implementation must compare them without rewriting
their expected outcomes to make the candidate pass.
