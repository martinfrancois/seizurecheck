# Design

## Context

`docs/architecture/analysis-model.md` is the design of the whole analysis. Its section on the
photometric model names the screens for PQ and HLG content, and its rule set tables name each
rule set's HDR limits. `seizurecheck-core` had SDR models only and refused PQ and HLG content. This
page says how the HDR models and limits are laid out in the code and which points the analysis
model left open.

## Goals / Non-Goals

**Goals:**

- A verdict on PQ and HLG content under the five rule sets, identical on every platform.
- PQ and HLG in BT.2020 and P3 primaries, at every bit depth from 8 to 16, narrow and full range,
  as R'G'B' or as non-constant-luminance Y'CbCr.
- Each rule set's HDR limit as data, with its clause.
- No change to any SDR table or SDR result.
- A result says which photometric model its verdict used.

**Non-Goals:**

- Tone mapping, Dolby Vision, decoding, regular patterns and the warning for extended flashing.
- The HDR reading of NHK/JBA, whose rule set is not on `main` yet.
- Speed. The HDR runs are measured and reported. Nothing was tuned.

## Decisions

- `PhotometricModel` gains `Pq` and `Hlg`, and `for_content` returns a model for every transfer
  function, so it no longer returns a `Result`. `PhotometryError::UnsupportedTransfer` and
  `AnalysisError::Photometry` go: no content is refused for its transfer function any more.
  Constant-luminance Y'CbCr and ICtCp have no `Matrix` variant, so a decoder refuses them before
  the analysis sees a frame.
- The PQ table holds absolute luminance per component, up to 655,360,000 units. `MAX_LIGHT` goes
  from 2^28 to 2^30, and the chromaticity division moves to 128 bits, because `9 * Y` shifted by
  16 bits leaves 64 bits for white at 10,000 cd/m2. The SDR results do not depend on the width of
  that division.
- The HLG table holds scene light per component, in units of 2^-24 of nominal peak. The weighted
  sum is the scene luminance in the same units, and a second table of 65,537 entries, one per
  2^8 units, turns it into display luminance with the system gamma, by a line between the two
  nearest entries. A table indexed by scene luminance at full resolution would take 64 MiB. The
  line is within 8 units of 1/65,536 cd/m2 of the curve. The red flag and the chromaticity use the
  scene light: the gain of the system gamma is the same for all three components and cancels in
  both ratios.
- P3 with the D65 white is a new `Primaries` variant with its integer matrix, derived from SMPTE EG
  432-1 like the matrix of BT.2020, and the weights of the matrix's middle row.
- `FlashRule` gains `hdr_critical_difference`, and `critical_difference_for(transfer)` picks one
  of the two. Detection stages are keyed by the critical difference they use, so under PQ or HLG
  ITU-R, WCAG and the Trace proposal each get a detection stage of their own and Ofcom and ISO
  share one.
  - ITU-R BT.1702-3: 20 cd/m2 below 160, a Michelson contrast of more than 1/17 above.
  - WCAG 2.3.1: 20 cd/m2 below 160, 1/17 or greater above, the Understanding page's wording.
  - Trace 2024: 10% and 80% of a reference of 200 cd/m2, and 1/17 or more.
  - Ofcom and ISO 9241-391: the SDR limits, the same constant in both fields.
- `RuleSetResult` gains `photometric_model`. The analysis already returns the colour
  description, so a report can say which model and which tags a verdict rests on, which the
  mis-tagged case needs.
- Four interpretations are new: `pq-at-its-absolute-luminance` and `hlg-on-a-1000-cd-m2-display`
  under every rule set, `no-hdr-rule-so-the-sdr-limits-apply` under Ofcom and ISO, and
  `hdr-limits-of-the-understanding-page` under WCAG. Each is listed only for the content it is
  about, through the new conditions `PqContent`, `HlgContent` and `HdrContent`.
- The analysis versions go up: ITU-R, Ofcom and ISO from 2 to 3, WCAG and the Trace proposal from
  1 to 2. The pinned digests of the Trace videos stay the same, because those videos are SDR.
- `seizurecheck-testgen` gains the encodings `Bt2100Pq` and `Bt2100Hlg`: BT.2020 primaries, narrow
  range. The threshold tests define their videos with them at 10 and 12 bit.

## Risks / Trade-offs

- [No public HDR test media exist] -> The threshold tests are the only evidence. Their expected
  luminances come from a model of BT.2100 in 60-digit decimal arithmetic, written apart from the
  code, which also gave the digest of every table.
- [A file with wrong tags gets a verdict about the wrong luminance] -> The result names the
  colour description and the photometric model, and a test shows PQ read as SDR video passing
  where the same frames as PQ fail.
- [Code values above nominal peak are clipped] -> A change between two of them is no transition.
  ADR 0090 names this.
- [NHK/JBA's HDR reading is not part of this change] -> It follows once the NHK/JBA rule set is
  on `main`, with the HDR critical difference field this change adds. Issue #25 tracks it.
