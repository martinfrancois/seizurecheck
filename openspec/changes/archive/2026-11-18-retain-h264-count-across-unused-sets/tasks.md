## 1. Evidence and regression

- [x] Verify pinned FFmpeg handling and preserve the original implementation branch.
- [x] Observe the complete-file missing-frame regression fail while the complete control passes.
- [x] Observe packet regressions fail for unused sets, equal descriptions and gaps-flag switches.

## 2. Implementation and verification

- [x] Compare active frame-number properties at slices and retain unrelated-set continuity.
- [x] Add reproducible fixtures, digests and documentation.
- [x] Pass focused decoder controls, formatting, Clippy, ADR and strict OpenSpec checks.
- [x] Archive the decoding specification.

## After archive

Native review and final full CI must pass before handoff. Record their results on the exact
published commit in the pull request.
