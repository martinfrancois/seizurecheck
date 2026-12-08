# Tasks

## 1. Tests first

- [x] 1.1 `crates/seizurecheck-cli/tests/cli.rs`: each unit with decimals, a diagonal and a width
      and height in the JSON report; a refusal of each kind through the command; either option
      alone; the summary's line for three stated forms and the hint
- [x] 1.2 `crates/seizurecheck-cli/tests/reports.rs`: the JSON fields of a diagonal and of a width
      and height
- [x] 1.3 `crates/seizurecheck-core/tests/flash/stated_viewing.rs`: the picture of a diagonal, its
      windows and its WCAG limit, a screen and a distance to the micrometre, the 1 km limit
- [x] 1.4 `crates/seizurecheck-report/tests`: the stated words in the HTML report and the summary,
      the JSON and the schema

## 2. Implementation

- [x] 2.1 `Length`, `LengthUnit`, `Screen` and `StatedViewingCondition::picture` in the core;
      verified by the tests of 1.3
- [x] 2.2 `quantity.rs`, `--screen` and `--distance`; verified by its unit tests and 1.1
- [x] 2.3 The report model, the schema, the brief and HTML words; verified by 1.2 and 1.4

## 3. Records and docs

- [x] 3.1 ADR 0369, notes in ADR 0070, ADR 0106 and ADR 0362, `docs/README.md`; verified by
      `cargo xtask check-adr`
- [x] 3.2 `CONTEXT.md`, the README, `docs/reading-the-output.md`,
      `docs/what-a-pass-does-not-cover.md` and its new row, issue 617, `--help`
- [x] 3.3 The demo recorded again with `docs/demo/record.sh`

## Workflow follow-up

- The change is archived in the same pull request.
