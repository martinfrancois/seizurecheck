# Evidence for six Trace timing dispositions

[ADR 0266](../adr/0266-resolve-six-trace-timing-disagreements-from-source-evidence.md) accepts
these six project dispositions under ADR 0256. Original expectations remain unchanged. This is
not publisher adjudication and does not resolve the six broadcast videos or four additional
kind-only disagreements in the [ledger](../reference-set/trace-disagreements.md).

## What the primary sources distinguish

The [pinned Trace Center proposal](https://github.com/traceRERC/pseGuidelines/blob/48d0c20f22a3333f64f444159b52c8c9eb097c71/pseGuidelines.md)
sets a 66 ms qualifying duration for luminance or color changes. Section 6.4.1 and Figure 8 of
[Jordan and Vanderheiden 2024](https://doi.org/10.1145/3694790) distinguish its sampled endpoints.
Figure 8's timing brackets start at the first changed sample. At 30 fps, rises C and D qualify
after two changed samples; E does not qualify after three. At 60 fps, D qualifies after four
changed samples and E does not after five.

For two changed samples at 30 fps, time from the first changed sample is 1/30 s. Time from the
preceding unchanged sample is 2/30 s. These are 33.333... and 66.666... ms respectively. The
latter exceeds 66 ms; rounding it down would change the rule. The explicit two-frame examples
at 24 and 25 fps also exclude a rounding explanation: old-sample durations would be 83.333...
and 80 ms, while first-changed durations are 41.666... and 40 ms.

The figure caption says 60 ms, unlike the body and proposal's 66 ms. Both bounds classify the
30 fps events here identically. This decision does not establish an author-confirmed caption
correction or resolve cases with elapsed durations greater than 60 and at most 66 ms. The
paper reports no experimental PSE data establishing this duration value; it remains a proposed
rule rather than a demonstrated physiological boundary.

## Original inputs and exact event witnesses

All paths below are relative to `crates/psecheck-testgen/vendor/pse-test-media/`, upstream
`ef78542aad496827f25064f57aaf13d6a741ba75`. Each case is the original
`video_creation/<set>/<name>.json`; its expectation comes from that set's original CSV. Follow
its `temporal_color` and `spatial` paths, without substituting a pattern inferred from the name.
All six original expectations are pass. Recorded results fail for the kind shown below.

CSV rows are one-based. Ten generator padding frames make row r zero-based video frame r+9,
shown at (r+9)/30 s. Event frames below use that zero-based video convention. Peak counts use
a half-open trailing second. The competing old-sample calculation retains only adjacent-sample
qualifications at 30 fps; first-changed timing also admits a two-step qualification. Consecutive
qualifying events in the same direction remain one run. All target color samples have alpha 255.

| Set/video | Kind | Example source rows and values | Old-sample peak | First-changed peak | Seven-run witness frames |
| --- | --- | --- | ---: | ---: | --- |
| `trace24_30fps_01/f003l032` | luminance | 1..3: gray 108,136,158 | 3 | 7 | 12,13,21,23,32,34,41 |
| `trace24_30fps_01/f005y031` | luminance | 12..14: gray 136,108,64 | 5 | 7 | 11,13,21,23,31,33,40 |
| `trace24_30fps_01/f011l038` | luminance | 1..3: gray 222,234,246 | 3 | 7 | 12,13,21,23,32,34,41 |
| `trace24_30fps_01/f012y035` | luminance | 12..14: gray 209,194,177 | 5 | 7 | 11,13,21,23,31,33,40 |
| `trace24_30fps_combo01/f003_001p` | red | 5..7 and 7..9, below | 5 | 7 | 11,12,16,18,21,22,40 |
| `trace24_30fps_combo01/f010_001p` | red | 5..7 and 7..9, below | 5 | 7 | 11,12,16,18,21,22,40 |

These are independent calculations from the source samples, not measured verdicts under a
second production algorithm. Floating-point sRGB/CIE calculations give the margins below;
frame durations and counting-window membership use exact frame differences. The production
regression separately checks the original definitions through the public analysis API.

The example luminance endpoint differences are respectively 0.1919546, 0.1949319, 0.1911211
and 0.1979397 of peak luminance, all above 0.1. Each intervening adjacent step is below 0.1.
The l032/l038 sequences add events at CSV rows 3,14,23,25,32. The y031/y035 sequences add an
event at row 14; that direction change also makes a later same-direction event start a new run.
Each seven-run witness spans 29 frames, strictly less than one second.

### The red sequence

Rows 5..7 of `combo_flash_patterns/30fps/001p.csv` are RGB (149,34,68), (139,50,50), (60,132,132).
The CIE 1976 u'v' endpoint distance is 0.2167115, above 0.2, while the last adjacent pair is 0.1954633,
below 0.2. Rows 7..9 are (60,132,132), (139,50,50), (158,5,81), with endpoint distance 0.2374242.
The red endpoints exceed a linear red share of 0.8. These add leave/enter events at frames 16
and 18. Another qualifying entry at CSV row 4 continues the entry run already started at row 3.

The full list of red run starts is [11,12,16,18,21,22,40,41]. Eight starts span exactly one
second. A half-open second contains at most seven, not eight. Seven still exceeds the limit
of six. The adjacent-only run starts are [11,12,21,22,40,41], with a half-open maximum of five.
The count reported on a failure is capped at seven and is a lower bound; the independent
sequence establishes why these particular witnesses contain seven.

### Area and synchrony

Read each named PNG mask with the generator's nonzero-alpha recoloring rule. The target pixels
all follow the same temporal sequence, so the qualifying changes coincide. These 416x416
windows each exceed the required 43,264 changing pixels. The table gives top-left coordinates
and the count inside that window, not an isolated-pixel maximum.

| Case mask | Window top-left | Pixels |
| --- | --- | ---: |
| f003, both luminance and red cases | 448,664 | 46,080 |
| f005 | 1024,660 | 46,080 |
| f011 | 1280,240 | 45,824 |
| f012 | 448,240 | 45,824 |
| f010 | 576,600 | 46,080 |

The Trace threshold is applied to each transition. Because the same target mask supplies
each listed event, every event in a witness has the required area at the same instant.

## What stays unresolved

Six broadcast videos cover eighteen expectations under ITU-R, Ofcom and provisional ISO.
Their target masks contain 522,240 pixels, above the 518,400 full-frame quarter. Their timing
traces also distinguish endpoint choices, but Trace's proposal does not establish the broadcast
standards' intended algorithm. In particular:

* Does gray 158->177->194 at 30 fps, `broadcast_30fps_01/f006l034` rows 1..3, qualify when neither
  adjacent step reaches the critical difference? If duration excludes it, which normative
  provision sets the bound and its sampled starting point?
* Does Ofcom's nine-frame pacing allowance mean nine frames at 30 fps or a duration derived from
  25 fps? In f001y033, f005y036 and the y038 interference target, rising-run frames are
  [11,21,31,40], with gaps [10,10,9]. In f006l034 they are [12,21,32,41], with gaps [9,11,9].
  A literal nine-frame allowance and a fixed 360 ms allowance give different answers.
* For the Trace authors, is 66 ms the intended bound for durations in (60,66] ms despite the
  figure caption? This separate question does not alter any witness in the six accepted cases.

Relevant primary broadcast sources are
[Ofcom guidance](https://www.ofcom.org.uk/siteassets/resources/documents/tv-radio-and-on-demand/broadcast-guidance/programme-guidance/broadcast-code-guidance/section-2-guidance-notes.pdf),
Annex 1, paragraphs 2 through 4, and
[ITU-R BT.1702-3](https://www.itu.int/dms_pubrec/itu-r/rec/bt/R-REC-BT.1702-3-202311-I!!PDF-E.pdf),
Annex 1, Guideline 1. Neither supplies the proposed 66 ms sampled algorithm.
The ISO draft clauses 3.1, 5.2.1 and 5.2.2 do not settle it either; the published 2016 text remains
unverified and the verdict provisional. The four additional kind-only cases are examined separately in
[the kind-only evidence](trace-kind-only-evidence.md): two Trace cases are accepted under ADR0268
and two broadcast cases remain unresolved. No broadcast disposition is accepted here.

## Regression protection

`the_six_trace_timing_dispositions_keep_their_source_event_failures` in
`crates/psecheck-core/tests/flash/trace.rs` preserves each original CSV pass, the measured failure
kind, first failure frame and seven-transition threshold. It analyses only these six definitions, so a focused run does not initialize the
whole Trace catalog.
The adjacent-only alternative would lose the qualifying failures. Existing Figure 8 controls in
`slow_changes::only_wcag_counts_the_three_step_rise_at_30_frames_per_second` also reject an
implementation that admits a three-step rise at 30 fps by rounding 66.666... ms down.

The exact disagreement and kind ledgers, agreement totals and actual-result digest remain
unchanged. No altered CSV, regenerated recording or analysis-version bump is part of this decision.
