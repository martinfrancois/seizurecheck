## 1. Implementation

- [x] 1.1 Add pixel-exact window overlap checks to `BitSlicedBand` and `Counter`
- [x] 1.2 Track `denied_by_red` in `TierState` without closing or resetting `TierUse`
- [x] 1.3 Wire overlap detection into both streaming (`Analysis::take_counted`) and `batch_all6` (`prepare_all6_p1b`)
- [x] 1.4 Allow `Limit::Flashes` under `rule 1 (3)` in `seizurecheck-cli` mapping and raise `NHK_JBA_2020.analysis_version` to 2

## 2. Verification and Documentation

- [x] 2.1 Add NHK/JBA regression tests covering vivid red inside and outside the flash area and in-window timing
- [x] 2.2 Record ADR 0407, narrow ADR 0050, update `docs/standards/nhk-jba-2020.md`, `docs/README.md`, and `openspec/specs/nhk-jba-guideline/spec.md`
