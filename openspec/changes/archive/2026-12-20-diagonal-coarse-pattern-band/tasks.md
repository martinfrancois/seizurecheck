# Tasks

## 1. Tests first

- [x] 1.1 `crates/seizurecheck-core/src/pattern/band.rs`: the band of a 27-inch diagonal for a
      1080 by 1920 and a 1920 by 1080 frame
- [x] 1.2 `crates/seizurecheck-core/tests/pattern/diagonal.rs`: coarse stripes in a vertical and a
      landscape video on a diagonal, the stated picture, the interpretation
- [x] 1.3 `crates/seizurecheck-report/tests/json.rs`: the second figure under a diagonal
- [x] 1.4 `crates/seizurecheck-cli/tests/findings.rs`: both figures in the JSON and HTML reports
      under `--screen 24in --distance 70cm`
- [x] 1.5 `crates/seizurecheck-core/src/pattern/band.rs`: a diagonal of a micrometre gives a band

## 2. Implementation

- [x] 2.1 `StatedViewingCondition::coarse_end_screen` and the band; verified by 1.1 and 1.2
- [x] 2.2 The interpretation `pattern-coarse-end-on-a-16-9-screen` and `ReliedOn::ScreenDiagonal`;
      verified by 1.2
- [x] 2.3 The renamed stripe-period figure in the core, the mapping, the report model, the schema
      and the HTML words; verified by 1.3 and 1.4
- [x] 2.4 `schema_version` 2.0 for the renamed field; verified by the schema and report tests
- [x] 2.5 The analysis versions of the four rule sets with a pattern rule; verified by
      `the_rule_sets_pin_their_analysis_versions` and the result digests

## 3. Records and docs

- [x] 3.1 ADR 0442, the note in ADR 0369, the row in ADR 0165, `docs/README.md`; verified by
      `cargo xtask check-adr`
- [x] 3.2 The architecture pages and `docs/what-a-pass-does-not-cover.md`

## Workflow follow-up

- The change is archived in the same pull request.
