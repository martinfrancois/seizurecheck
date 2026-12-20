# Tasks

## 1. Tests first

- [x] 1.1 Command tests in `crates/seizurecheck-cli/tests/reports.rs` on animated PNGs with a
      `cICP` chunk of code 4 and code 5 and on full-range Y'CbCr in Matroska, failing before the
      change
- [x] 1.2 Table entries of the 2.8 power on both sides of 20 and 160 cd/m2 and the 18 table
      digests in the core's photometry tests
- [x] 1.3 The decoder's tag table for code 5 and a test of `Options::transfer`

## 2. Implementation

- [x] 2.1 `Transfer::Gamma28`, `PhotometricModel::Gamma28` and its table
- [x] 2.2 The two interpretations of the 2.8 power in the six rule sets
- [x] 2.3 The decoder's mapping of code 5 and `Options::transfer`
- [x] 2.4 `RuleSetResult::measured_on_displays`, `measured_with`, `also_measured_with` and their
      checks, the HTML and summary words, schema 1.1
- [x] 2.5 The second pass and the combined results in the command
- [x] 2.6 The analysis versions of ITU-R, WCAG, the Trace proposal and NHK/JBA

## 3. Records

- [x] 3.1 ADR 0433, the note in ADR 0332, the rows in ADR 0165, `docs/README.md`
- [x] 3.2 `CONTEXT.md`, the page of what a pass does not cover, issue 789
- [x] 3.3 The real-footage results with the new analysis versions
