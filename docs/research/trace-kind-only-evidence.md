# Evidence for two Trace kind-only dispositions

[ADR 0268](../adr/0268-resolve-two-trace-kind-disagreements-with-endpoint-controls.md) accepts
`trace24_30fps_combo01/f005_001fl` and `f012_002fl` under the Trace Center 2024 proposal.
Both original CSV rows expect luminance failure alone. Both recorded results also fail for red.
Their overall verdict agrees, but the extra kind is a separate disagreement. This project
disposition preserves the original answers and does not claim publisher adjudication.

## Source identity and applicable rule

Source paths below are relative to `crates/psecheck-testgen/vendor/pse-test-media/`, upstream
`ef78542aad496827f25064f57aaf13d6a741ba75`. The original definitions are
`video_creation/trace24_30fps_combo01/f005_001fl.json` and `f012_002fl.json`, with expectations
from that directory's `trace24_30fps_combo01.csv`. They use
`combo_flash_patterns/30fps/001fl.csv` and `002fl.csv` respectively.

The [pinned proposal](https://github.com/traceRERC/pseGuidelines/blob/48d0c20f22a3333f64f444159b52c8c9eb097c71/pseGuidelines.md)
counts luminance and red separately and permits a transition to qualify for both. Its red
transition uses saturated-red state-to-state chromaticity distance; the color states across
flashes need not repeat exactly. Its duration applies to color as well as luminance. The
[first-changed endpoint evidence](trace-timing-evidence.md) admits these two-step changes at
30 fps. Suppressing red merely because luminance also fails would contradict the proposal.

## Independent event traces

CSV rows are one-based. Ten padding frames make row r video frame r+9, zero-based, at time
(r+9)/30 seconds. A two-step change lasts 33.333... ms from its first changed sample and
66.666... ms from the preceding unchanged sample. There is no threshold-rounding tie here.

For `001fl`, rows 29 through 31 are RGB (158,5,81), (149,34,68), (129,107,193).
Their linear red shares are 0.8031538, 0.8028513 and 0.2439641. Adjacent CIE 1976 u'v'
distances are 0.0318264 and 0.1944140, both below 0.2. The endpoint distance is 0.2014037,
so the older-red comparison adds a departure at row 31, frame 40. The first seven red run
starts are [16,17,26,27,36,37,40], spanning 24 frames. Another entry at frame 42 raises the
source-calculated half-open peak to eight. The failure already exists at frame 40 and does
not depend on that eighth event or a general rule for curved chromaticity paths.

For `002fl`, rows 10 through 12 are RGB (158,5,81), (139,50,50), (60,132,132).
Their red shares are 0.8031538, 0.8018726 and 0.0891834. The adjacent distances are 0.0703900
and 0.1954633, but the endpoint distance is 0.2374242. The added departure is frame 21.
Rows 12 through 14 then show (60,132,132), (139,50,50), (149,34,68), with adjacent distances
0.1954633 and 0.0385638 and endpoint distance 0.2167115. The added entry is frame 23.
The seven-run witness is [11,12,21,23,31,32,40], spanning 29 frames.

Adjacent-only `001fl` has six red run starts within a second. Adjacent-only `002fl` has starts
[11,12,31,32,40,41]: six span exactly one second, and the half-open maximum is five. Counting
those six as lying within one half-open second would be wrong. First-changed timing raises
its maximum to seven. Same-direction qualifying events continue a run; they do not each add
a count. No same-red endpoint pair in these inputs exceeds 0.2, so this decision does not
exercise the detector's same-red-state exclusion.

These event traces are independent calculations from the source samples with exact frame
intervals and floating-point sRGB/CIE conversion. They are not production results under a
second algorithm. The reported failure count is capped at seven and is a lower bound; the
eight-run peak of `001fl` above is source-calculated, not an uncapped API measurement.

## Area witnesses

Both target color sequences are opaque and apply to the same mask on every listed event.
The `f005` mask has 46,080 changing pixels inside the 416 by 416 window beginning at
(1024,660). The `f012` mask has 45,824 inside the window beginning at (448,240). Each exceeds
43,264, one quarter of the window. The target pixels change together, so each witness event
meets the transition-area and synchrony requirements. This is not a single-pixel maximum.

## Public-API controls

The regression loads each original definition through `TraceMedia` and analyzes it with
`TRACE_2024`. It then changes exactly one color sample in an in-memory copy, preserving the
mask, other samples, cadence, padding, transfer function and original source files.

| Sequence | In-memory control | Original API result | Control API result |
| --- | --- | --- | --- |
| `001fl` | Replace row 29's (158,5,81) with row 30's (149,34,68) | luminance and red fail | luminance fails; no red failure |
| `002fl` | Replace row 10's (158,5,81) with row 11's (139,50,50) | luminance and red fail | luminance fails; no red failure |

Both originals have first red failure at frame 40 with reported count seven. Both controls
retain an overall fail because luminance still fails. Independently calculated red peaks
change from eight to six for `001fl` and seven to five for `002fl`; the calculated luminance
peak remains seven in both controls. The API regression asserts kind presence/absence, not
these uncapped source peak counts.

`the_two_trace_kind_only_cases_keep_luminance_when_the_red_endpoint_is_removed` in
`crates/psecheck-core/tests/flash/trace.rs` checks all four analyses, both original CSV kind
expectations and the exact replaced colors. Its focused execution analyzes only these cases,
without initializing the full Trace catalog. The original-versus-control test passed on the
existing detector; no detector change was needed. Existing overall and kind ledgers and
actual-result pins stay unchanged.

## Broadcast questions remain open

`broadcast_30fps_combo01/f006_001fl` and `f008_002fl` use the same temporal sequences, but their
six ITU-R, Ofcom and provisional ISO kind pairs need a standards-specific duration decision.
Their masks each exceed the full-frame quarter; the unresolved question is applicability of
the imported endpoint/timing rule, not insufficient target area.

For the applicable authority: does saturated-red A, then saturated-red B, then nonred C at
30 fps qualify when A-C exceeds 0.2 but B-C does not? Which provision sets the time bound and
the sampled starting point? Attach the exact source triples above. The Trace proposal's answer
cannot settle broadcast authority. No original-author rationale for the CSV labels is assumed.
These two broadcast kind-only cases and all six broadcast overall timing cases remain open
under [issue 181](https://github.com/martinfrancois/psecheck/issues/181).
