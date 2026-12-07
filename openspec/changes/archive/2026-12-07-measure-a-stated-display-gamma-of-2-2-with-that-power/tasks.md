# Tasks

## 1. Tests first

- [x] 1.1 Command tests in `crates/seizurecheck-cli/tests/reports.rs` on animated PNGs with a
      `gAMA` chunk, failing before the change
- [x] 1.2 Table entries on both sides of 20 and 160 cd/m2 and the 18 table digests in the core's
      photometry tests
- [x] 1.3 The decoder's tag table and a fixture that states code 4

## 2. Implementation

- [x] 2.1 `Transfer::Gamma22`, `PhotometricModel::Gamma22` and its table
- [x] 2.2 The two interpretations in the six rule sets
- [x] 2.3 The decoder's mapping of code 4, the report's curve and the transfer function's name

## 3. Records

- [x] 3.1 ADR 0332, the notes in ADR 0042 and ADR 0075, the rows in ADR 0165, `docs/README.md`
- [x] 3.2 The analysis model, the page of what a pass does not cover, issue 494
