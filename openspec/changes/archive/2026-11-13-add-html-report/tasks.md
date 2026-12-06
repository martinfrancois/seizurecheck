# Tasks

## 1. Model

- [x] 1.1 Add `count_limits` to each rule set's entry, raise `schema_version` to `1.1`, update
      `tests/data/example-report.json` and regenerate the schema
- [x] 1.2 Refuse two count limits for one kind, with a test

## 2. HTML report

- [x] 2.1 Add `askama`, `base64` and `png`, and check that each new `Cargo.lock` entry is at least
      seven days old
- [x] 2.2 Write `tests/html.rs`, which covers the scenarios of the `report` spec, and see it fail
- [x] 2.3 Write the palette with its contrast tests, the formatting helpers, the view and the
      template until `cargo test -p seizurecheck-report` passes
- [x] 2.4 Write `tests/data/example-report.html` and look at it in a browser in the light and the
      dark theme at phone and desktop width
- [x] 2.5 Write the records listed in `adr.md` and run `cargo xtask check-adr`

## 3. Finish

- [x] 3.1 Update `README.md` and the record index in `docs/README.md`
- [x] 3.2 Run `ci/run` until it prints "All checks passed."

## Workflow follow-up

- Archive this change in the same pull request: `openspec archive add-html-report --yes`
- Run `ci/run` again after archiving
