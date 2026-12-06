# Proposal

## Why

`seizurecheck-core` refuses PQ and HLG content, so an HDR video gets no verdict at all. ITU-R
BT.1702-3 has a rule written for HDR programmes, WCAG's Understanding page and the Trace Center
2024 proposal name HDR limits, and Ofcom and ISO 9241-391 have limits in cd/m2 that apply to the
light of any screen. This change measures HDR content and gives it a verdict under the five rule
sets.

## What Changes

- Add the PQ model, at the absolute luminance the PQ curve of ITU-R BT.2100 codes, and the HLG
  model, on the BT.2100 reference display with its peak at 1,000 cd/m2 and a system gamma of
  1.2. Both work for BT.2020 and for P3 primaries with the D65 white, at every bit depth from 8
  to 16, in both ranges, as R'G'B' or as non-constant-luminance Y'CbCr.
- PQ and HLG levels above 1 show nominal peak, and HDR metadata changes nothing. Constant-luminance
  Y'CbCr and ICtCp have no matrix in the colour description, so a decoder refuses them.
- Give each rule set a critical difference for HDR content: ITU-R a Michelson contrast of more
  than 1/17 above 160 cd/m2, WCAG one of 1/17 or greater, the Trace proposal one of 1/17 or more
  with a reference of 200 cd/m2, and Ofcom and ISO their SDR limits on the displayed luminance.
- A result names the photometric model its verdict used, and a verdict on HDR content lists the
  interpretations of its display and of its rule set's HDR rule.
- `seizurecheck-testgen` can define PQ and HLG videos.
- **BREAKING** for callers of the library: `PhotometricModel::for_content` returns the model
  instead of a `Result`, `PhotometryError::UnsupportedTransfer` and `AnalysisError::Photometry`
  are gone, and `PhotometricModel` and `PhotometryError` are `#[non_exhaustive]`. No release
  contains the library yet.
- Tone mapping, Dolby Vision, regular patterns, the warning for extended flashing and the HDR
  reading of NHK/JBA are not part of this change.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `photometry`: models for PQ and HLG content, P3 primaries, a second table under HLG, and no
  refusal of HDR content.
- `flash-analysis`: results name their photometric model, HDR content is detected with each rule
  set's HDR critical difference and lists its display, red flashes of HDR content, and the stage
  counts for HDR content.
- `itu-r-bt1702`, `ofcom-annex-1`, `iso-9241-391`, `wcag-2-3-1` and `trace-2024-proposal`: each
  rule set's HDR rule and its new analysis version.

## Impact

- `crates/seizurecheck-core`: new variants of `PhotometricModel` and `Primaries`, the constants
  `PQ_PEAK_CD_M2` and `HLG_PEAK_CD_M2`, `Photometer::system_gamma_table`, the field
  `FlashRule::hdr_critical_difference` with `critical_difference_for`, the field
  `RuleSetResult::photometric_model`, three new `ReliedOn` conditions and four interpretations.
- The analysis versions of ITU-R BT.1702-3, Ofcom and ISO 9241-391 go from 2 to 3, those of
  WCAG 2.3.1 and the Trace Center 2024 proposal from 1 to 2. The pinned digests of the SDR tables
  and of the results on Trace's videos do not change.
- With all five rule sets a 1920 by 1080 frame of 10-bit PQ or HLG content takes 324 bytes per
  pixel, 672 MB, against 370 bytes for SDR video, because HDR content has one photometric model
  and SDR video two. One thread took 18.9 to 312.0 ms per frame for PQ and 20.6 to 273.3 ms for
  HLG, against 24.2 to 288.7 ms for 10-bit SDR video in the same run. Over the 40 SDR runs,
  this branch took from 21% less to 13% more time than `main` measured just before it, 4% less
  on average, on a shared machine.
