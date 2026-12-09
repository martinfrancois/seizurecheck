# Trace reference disagreements

[ADR 0256](../adr/0256-evidence-backed-reference-acceptance.md) accepts demonstrated source
conflicts without changing original expectations. It does not accept an unresolved interpretation
merely because a test lists it. This page records the case decisions for the vendored Trace media
at upstream commit `ef78542aad496827f25064f57aaf13d6a741ba75` and the recorded results on
seizurecheck `bcf49975`. The source audit was made against `e81cd87852f6770064ed07aff471891492ae9729`;
the vendor inputs, flash ledger and recorded Trace outcomes are unchanged between those revisions.
The later timing audit in [ADR 0266](../adr/0266-resolve-six-trace-timing-disagreements-from-source-evidence.md)
and the broadcast audit in [ADR 0287](../adr/0287-the-eight-broadcast-trace-videos-keep-their-measured-failures.md)
use the same unchanged inputs and outcomes. These are project dispositions, not externally
adjudicated errata.

## Counts and acceptance status

There are 346 definitions, including twelve experimental scene definitions outside the seventeen
sets with applicable published expectations. Counts below concern flashes, as the lists do.

| Quantity | Count | Release disposition |
| --- | ---: | --- |
| Applicable videos | 334 | Original set unchanged |
| Videos agreeing under every applicable rule | 313 | Literal overall agreement only |
| Published video/rule-set expectations | 642 | Original answers unchanged |
| Matching published expectations | 607 | Literal agreement only |
| Overall disagreements | 35 across 21 videos | All listed below |
| Demonstrable source conflicts | 11 expectations across 9 videos | Accepted under ADR 0256, D1 through D4 |
| Trace two-frame timing disagreements | 6 expectations across 6 videos | Accepted under ADR 0266, Trace members of T-L and T-R |
| Broadcast two-frame timing disagreements | 18 expectations across 6 videos | Accepted under ADR 0287, broadcast members of T-L and T-R |
| Additional Trace kind-only disagreements | 2 pairs across 2 videos | Accepted under ADR 0268 |
| Additional broadcast kind-only disagreements | 6 pairs across 2 videos | Accepted under ADR 0287 |

Per-rule agreement is ITU-R 131/138, Ofcom 131/138, ISO 131/138, WCAG 48/52 and
Trace Center 2024 proposal 166/176. The 792 pinned outcomes also include NHK/JBA results for
which these lists state no expectation; they are not 792 published expectations.

The union of overall and kind disagreements is 25 videos and 43 video/rule-set pairs.
`RED_NOT_AS_LISTED` contains eight videos and sixteen red-kind expectations: the four T-R videos
already included in the overall count plus the four kind-only videos. Every disagreement has a
decision record. ADR 0287 was decided by the implementing agent under martinfrancois's delegation,
and martinfrancois accepted its eight dispositions on 2026-12-01. Accepting D1 through D4, the six
Trace timing dispositions and the eight broadcast dispositions adds nothing to the literal agreement
totals. ADR0268 separately accepts two Trace kind-only cases without changing those totals.

## Pattern failures on videos the lists pass

The lists give results for flashes, and no set tests regular patterns. The pattern check runs on
every video all the same, and the pinned outcomes hold its failures. With the default pattern
band of [ADR 0339](../adr/0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md)
it finds six stripe pairs of 267.6 pixels in the lower part of the mask `f003` or `a003` on four
videos:

| Video | The lists expect | Flash verdict | Overall verdict |
| --- | --- | --- | --- |
| `30fps_alternating_01/f003c038` | pass under ITU-R, Ofcom and ISO | pass | fail for a pattern under ITU-R, Ofcom, ISO and NHK/JBA |
| `broadcast_30fps_01/a003f031` | pass under ITU-R, Ofcom and ISO | pass | fail for a pattern under the same four |
| `30fps_alternating_01/f003f033` | fail under ITU-R, Ofcom and ISO | fail | fail, for a flash and a pattern |
| `broadcast_30fps_inf01/f003y038_f005cs035` | pass under ITU-R, Ofcom and ISO | fail | fail, for a flash and a pattern |

The counts on this page compare flash verdicts and do not move. ADR 0339 has the stripe periods,
areas and luminances of the four, and what published research says about each.

## Exact overall disagreements

B means each of ITU-R BT.1702-3, Ofcom Annex 1 and ISO 9241-391. T means the
Trace Center 2024 proposal; W means WCAG 2.3.1. The direction is original CSV expectation to
recorded flash verdict. All source paths below are relative to
`crates/seizurecheck-testgen/vendor/pse-test-media/`. Each row's definition is
`video_creation/<set>/<video>.json`, and its list is `video_creation/<set>/<set>.csv`.

| Set/video | Rules | Expected → recorded | Evidence group |
| --- | --- | --- | --- |
| `broadcast_30fps_01/f001y033` | B × 3 | pass → fail | T-L |
| `broadcast_30fps_01/f005y036` | B × 3 | pass → fail | T-L |
| `broadcast_30fps_01/f006l034` | B × 3 | pass → fail | T-L |
| `broadcast_30fps_combo01/f001_001p` | B × 3 | pass → fail | T-R |
| `broadcast_30fps_combo01/f007_001p` | B × 3 | pass → fail | T-R |
| `broadcast_30fps_inf01/f003y038_f005cs035` | B × 3 | pass → fail | T-L |
| `broadcast_30fps_inf02/f003tf01_f005ico01` | B × 3 | fail → pass | D1 |
| `trace24_30fps_01/f003l032` | T | pass → fail | T-L |
| `trace24_30fps_01/f005y031` | T | pass → fail | T-L |
| `trace24_30fps_01/f011l038` | T | pass → fail | T-L |
| `trace24_30fps_01/f012y035` | T | pass → fail | T-L |
| `trace24_30fps_combo01/f003_001p` | T | pass → fail | T-R |
| `trace24_30fps_combo01/f010_001p` | T | pass → fail | T-R |
| `trace24_30fps_inf01/f003cr013a_a004fr013` | T | pass → fail | D3 |
| `trace24_30fps_inf01/f011cr013a_f007cr013` | T | pass → fail | D3 |
| `trace24_30fps_sync01/05m70f007_05n30ff007` | T | fail → pass | D4 |
| `trace24_30fps_sync01/05m90f033_05n10f033` | T | pass → fail | D4 |
| `wcagc_30fps_area01/f011f014` | W | fail → pass | D2 |
| `wcagc_30fps_area02/f012fr014` | W | fail → pass | D2 |
| `wcagc_30fps_area03/f011f005` | W | fail → pass | D2 |
| `wcagc_30fps_area03/f012fr013` | W | fail → pass | D2 |

## Accepted source conflicts

D1 through D4 are independent contradictions between the original source data and its listed
answer under the stated rule. Acceptance preserves each listed answer, records the actual
result separately, and retains the regression checks described below. Choosing which upstream
artifact to correct remains the publisher's decision.

### D1: the visible luminance never reaches the critical difference

`broadcast_30fps_inf02/f003tf01_f005ico01.json` sets opaque background grey 64. Its two temporal
files, `lum_flash_patterns/30fps_broadcast_interference/ico01.csv` and `tf01.csv`, use only
transparent grey 1 and opaque grey 90. Read the alpha as well as the RGB columns. The upstream
generator recolours every nonzero-alpha mask pixel, then composites the layer over the background.
Grey 1 is not a visible state.

For a grey code value `c` in this range, sRGB relative luminance is
`((c / 255 + 0.055) / 1.055) ** 2.4`. Substituting 90 and 64 gives
`0.10224173308810132 - 0.05126945837404324 = 0.05097227471405808`, or 10.1945 cd/m2 at
reference white 200. That is below the 20 cd/m2 critical difference in ITU-R BT.1702-3 Annex 1
Guideline 1 and Ofcom Annex 1 paragraph 3, also used by the ISO rule set. Both
states are neutral. The recorded pass contradicts the listed fail for all three rules, but
changing the count cannot supply a missing transition. A background of grey 1 would cross the
threshold; that is a different definition and is not substituted into this reference set.

### D2: the whole mask is smaller than the allowed area

Count nonzero-alpha pixels in `area_patterns/25pct_341x256/f011_on_341x256_fhd.png` and
`f012_on_341x256_fhd.png`. The counts are 21,282 and 21,402, each within bounds of 338 by 252.
A quarter of the configured 341 by 256 window is 21,824. Every translated window contains at
most the whole mask. Even counting each nonzero-alpha pixel at full weight, as the generator
does, leaves both below the permitted quarter in
[WCAG's general and red flash thresholds](https://www.w3.org/TR/WCAG22/#dfn-general-flash-and-red-flash-thresholds).
The four D2 definitions therefore pass on area despite their listed fail. Anti-aliasing does
not supply the missing area.

### D3: the shifted first pulse puts seven transitions inside one second

Read `lum_flash_patterns/30fps_interference/cr013alt_srgba.csv` in row order. Changes occur on
1-based data-row ordinals 5, 6, 12, 13, 22, 23, 32 and 33. The first seven span 27 frames, or
0.9 seconds at 30 fps. The unaltered `cr013` starts on rows 2 and 3. With ten frames of padding,
the first change moves from zero-based analysis frame 11 to 14. This is a count conflict, not
a question about a transition spread over two frames.

For each D3 JSON, take the nonzero-alpha pixel set A of its first spatial mask, subtract the
pixel set B of its second mask, and measure A minus B inside a 416 by 416 window. This gives a
lower bound unaffected by the later layer. Reproduce it by fixing the window's left edge at the
minimum x of A minus B, then scanning integer top edges from `min_y - 416` through `max_y`.
The remaining horizontal span fits inside 416 pixels in each case. The largest counts are
46,080 for `f003cr013a_a004fr013` and 45,824 for `f011cr013a_f007cr013`, both above 43,264.
The first layer's qualifying transitions therefore exceed the area limit even after excluding
every pixel the second layer could cover. Both recorded failures follow from the source frames.

### D4: the synchrony list reverses its own source descriptions

The pinned upstream
[synchrony-set README](https://github.com/traceRERC/pse-test-media/blob/ef78542aad496827f25064f57aaf13d6a741ba75/video_creation/trace24_30fps_sync01/README.md?plain=1#L15-L24)
places `05m70f007_05n30ff007` in its out-of-sync group and `05m90f033_05n10f033` in its failing
group. Their JSON metadata agrees; the CSV states the reverse.

In the former, temporal transitions coincide on row ordinals 2 through 7, but the seventh
transition is on rows 8 and 9 respectively. The 33.33 ms difference exceeds the proposal's
20 ms synchrony window. Nonzero-alpha mask counts are 32,000 and 12,800, with no overlap.
Each is below 43,264. Their earlier transitions add to 44,800; the needed seventh does not.
In the latter, both layers use the identical `f033` pattern. Their masks contain 40,000 and
4,800 pixels without overlap, within the same 320 by 320 bounds. The sum exceeds 43,264 in
one 416 by 416 window. The recorded pass and fail respectively have both spatial/temporal
and primary-source corroboration.

## Timing and kind disagreements

T-L comprises eight videos and sixteen expectations: four broadcast videos under three rules
each, plus four Trace-rule videos. Their JSON files name the temporal patterns.
For example, `l034` uses greys 158, 177 and 194, with relative luminances 0.3419144, 0.4396572
and 0.5394795. Each step is below 0.1, but the two together reach 0.1975651. The upstream
pattern README describes testing alternating-transition counting. Intent does not invalidate
the original pass expectation.

T-R comprises four videos and eight expectations. All use `combo_flash_patterns/30fps/001p.csv`.
CIE 1976 distances recomputed from its sRGB colours are 0.1954633 for rows 6 to 7, 0.2167115
for rows 5 to 7 and 0.2374242 for rows 7 to 9. The red endpoints have linear red shares above
0.8. Eight red run starts span exactly one second; at most seven lie in a half-open second.
Seven exceeds the six-run limit. This is a difference in which endpoints qualify, not threshold
rounding. The [exact event witnesses](../research/trace-timing-evidence.md#the-red-sequence)
distinguish qualifying events from run starts.

[ADR 0266](../adr/0266-resolve-six-trace-timing-disagreements-from-source-evidence.md) accepts
only the six Trace-rule cases, with primary-source endpoint evidence, exact source event and
area witnesses, and a dedicated public-analysis regression. Figure 8 and section 6.4.1 of the
paper distinguish first-changed dating from preceding-unchanged-sample dating. The first gives
33.333... ms for these two-step changes at 30 fps; the second gives 66.666... ms, above 66 ms.
The figure's 60 ms caption and the proposal's 66 ms body give the same answer for these cases.
No rounding down or publisher-confirmed correction is claimed. See the
[case evidence](../research/trace-timing-evidence.md).

[ADR 0287](../adr/0287-the-eight-broadcast-trace-videos-keep-their-measured-failures.md) accepts
the other six videos and eighteen expectations under ITU-R, Ofcom and ISO. Those texts
state no duration. They measure the darker image of a flash against the brighter one, and none
limits the comparison to neighbouring frames, which is how the lists were built. In the `y`
patterns the rise and fall the lists leave out holds 92 to 95% of the luminance above the
background of the one before it, which they count. In `l034` all four have the same peak. Ofcom's
nine frames are frames of 50 Hz television: the first edition of the ITU-R text says ten frames for
60 Hz, and the lists fail eight videos that a nine-frame allowance at 30 fps would pass. For red,
ITU-R and Ofcom define neither the saturated red nor a distance, and seizurecheck takes both from ISO,
whose text leaves the sampling open. martinfrancois's priority decides the twelve red
comparisons. The [broadcast evidence](../research/trace-broadcast-evidence.md) has the sources, the
numbers and the event traces. The decision rejects the reading of neighbouring frames. Since
[ADR 0325](../adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md) these rule sets count a change between
turning points however long it takes, and the measured failures and their dispositions stay.

These additional videos agree on an overall fail but disagree on the red kind:

| Set/video | Rules | Listed kind → recorded kind | Disposition |
| --- | --- | --- | --- |
| `broadcast_30fps_combo01/f006_001fl` | B × 3 | luminance only → luminance and red | Accepted, ADR0287 |
| `broadcast_30fps_combo01/f008_002fl` | B × 3 | luminance only → luminance and red | Accepted, ADR0287 |
| `trace24_30fps_combo01/f005_001fl` | T | luminance only → luminance and red | Accepted, ADR0268 |
| `trace24_30fps_combo01/f012_002fl` | T | luminance only → luminance and red | Accepted, ADR0268 |

[ADR 0268](../adr/0268-resolve-two-trace-kind-disagreements-with-endpoint-controls.md) accepts
only the two Trace kind-only cases. The [source traces and public-API controls](../research/trace-kind-only-evidence.md)
show that replacing one older-red sample removes red failure while preserving luminance failure.
Both original CSV kind expectations remain unchanged. ADR 0287 accepts the two broadcast videos
and their six kind pairs with the same single-row controls, run under the three broadcast rule
sets. Their evidence is thinner than for luminance, and the record says so.

A later disagreement gets the same treatment: record a source-backed decision for each affected
rule and kind, compare the competing endpoint and event traces, and protect the chosen distinction
with a regression. A decision may retain the applied reading if its evidence resolves the
competing reading; external adjudication is not required. An unresolved source ambiguity stays
open. If the trace exposes an implementation defect, correct it without replacing the original
expectation. The questions a publisher could still answer are in the
[broadcast evidence](../research/trace-broadcast-evidence.md#what-would-change-the-decision).
[ADR 0325](../adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md)
and [ADR 0291](../adr/0291-wcag-red-transitions-run-between-turning-points-of-the-red-share.md)
settled the upper bound of a flash transition's duration under ITU-R, Ofcom, ISO and NHK/JBA and
for WCAG red, which [issue 181](https://github.com/martinfrancois/seizurecheck/issues/181) asked
for. The Trace proposal and NHK/JBA scene changes keep the 66 ms.
The [first-release checklist](../first-release-checklist.md#the-evidence) records the results
for all four gates in [release acceptance issue 245](https://github.com/martinfrancois/seizurecheck/issues/245).

## Reproduction and regression protection

Use the vendored JSON, CSV and PNG inputs at the commit above. Follow the generator's compositing
and padding rules in [Trace research](../research/trace-test-media.md#how-a-definition-becomes-frames).
The D1 formula, D2 mask count, D3 row/window procedure and D4 layer comparison are independent
source checks; none needs the analyzer's verdict as its premise. This page records their measured
results, not a new rendering of the whole catalog.

`crates/seizurecheck-core/tests/flash/trace.rs` analyses each original definition through the public
analysis API. `every_trace_expectation_is_met_or_listed_as_not_met` requires exact equality
between actual overall disagreements and `NOT_MET`, rejecting both unlisted and stale entries.
`every_expectation_that_is_not_met_has_a_reason_and_names_a_test` checks their identity and reason.
`the_combined_sets_fail_for_the_kinds_their_lists_name` checks the exact red-kind exceptions.
`agreement_per_set` protects the literal totals. Result-digest tests pin actual per-video outcomes,
and `crates/seizurecheck-core/tests/flash/trace-reference-results.tsv` records them separately from
original expectations. A change in any accepted case needs review of its evidence, not a silent
update to the ledger or digest.

Run the ledger checks with `CARGO_BUILD_JOBS=4 ci/run cargo test -p seizurecheck-core --test flash trace::`.
The full `ci/run` includes them, so a separate catalog run is unnecessary when full validation is
already required. Passing these checks verifies recorded behavior; release acceptance also needs
the case decisions and the other three gates of ADR 0256.
