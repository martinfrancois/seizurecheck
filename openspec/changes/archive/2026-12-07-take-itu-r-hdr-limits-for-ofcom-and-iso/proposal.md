## Why

Under Ofcom and ISO 9241-391, PQ or HLG content whose darker state is at 160 cd/m2 or more had no
luminance transition, however bright the other state. A whole-frame PQ flash between 199.3 and
1,004.2 cd/m2 at six and a quarter flashes a second passed both rule sets and failed the other
four (issue 415). Both texts state their limits for a screen that ends at 200 cd/m2 and have no
rule for HDR content. ITU-R BT.1702-3 has the same numbers and says how they continue on HDR
programmes.

## What Changes

- On PQ and HLG content with the darker state at 160 cd/m2 or more, the Ofcom and the ISO rule
  set count a change with a Michelson contrast of more than 1/17 as a transition, the limit of
  ITU-R BT.1702-3, Annex 1, Guideline 1. Below 160 cd/m2 each keeps its own 20 cd/m2 or more.
- Stripes of a regular pattern on such content count by the same limit.
- The interpretation `hdr-limits-from-itu-r` replaces `no-hdr-rule-so-the-sdr-limits-apply`. Its
  lenient reading, the limits as the texts state them for a screen of 200 cd/m2, is not
  evaluated, and a luminance flash failure or a pattern failure on HDR content names it.
- No result on SDR content changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `ofcom-annex-1`: the requirement for HDR content, and the scenario for bright HDR stripes of
  the pattern requirement.
- `iso-9241-391`: the requirement for HDR content.
- `flash-analysis`: the stages HDR content takes now that three rule sets share one critical
  difference, and the tagged PQ scenario, which fails all five rule sets.

## Impact

`crates/seizurecheck-core/src/rule_set/ofcom_annex_1.rs`, `iso_9241_391.rs`, `itu_r_bt1702.rs`
and `interpretation.rs`; the tests `tests/flash/hdr.rs`, `tests/flash/analyzer.rs`,
`tests/flash/nhk_jba/hdr.rs`, `tests/flash/generated_digest.rs`, `tests/pattern/photometry.rs`
and `tests/rule_set.rs`; ADR 0333 with notes in ADR 0042 and ADR 0094 and the table of ADR 0165; the Ofcom and ISO digests, the analysis model,
the pattern model and the page of what a pass does not cover. Analysis versions stay at 1
(ADR 0329). The Trace digests and the recorded real-footage results stay the same: both hold SDR
content only.
