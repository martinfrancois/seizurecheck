# Tasks

## 1. Tests first

- [x] 1.1 `crates/seizurecheck-core/tests/flash/shown_at.rs`: the windows and limits of issue 404,
      another shape, the broadcast verdicts, fine patterns, the interpretations
- [x] 1.2 `crates/seizurecheck-core/src/pattern/band.rs`: the band at sizes shown at
- [x] 1.3 `crates/seizurecheck-cli/tests/cli.rs`: the 300 by 200 animation with a 150 by 120 and a
      200 by 150 patch, the summary and the JSON, each refusal, the mix with `--screen` or
      `--distance`

## 2. Implementation

- [x] 2.1 `ViewingCondition::ShownAt`, the windows, the band and the interpretations in the core;
      verified by 1.1 and 1.2
- [x] 2.2 `quantity::shown_at` and `--shown-at`; verified by 1.3
- [x] 2.3 The report model, the schema, the brief and HTML words; verified by 1.3 and the report
      tests

## 3. Records and docs

- [x] 3.1 ADR 0370, notes in ADR 0021 and ADR 0106, rows in ADR 0165, `docs/README.md`; verified
      by `cargo xtask check-adr`
- [x] 3.2 `CONTEXT.md`, the architecture pages, the README, `docs/reading-the-output.md` and its
      section "Checking content of a web page", `docs/what-a-pass-does-not-cover.md`, `--help`

## Workflow follow-up

- The change is archived in the same pull request.
