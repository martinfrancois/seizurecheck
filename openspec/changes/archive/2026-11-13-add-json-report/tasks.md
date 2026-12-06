# Tasks

## 1. Crate

- [x] 1.1 Add `crates/seizurecheck-report` to the workspace with `serde`, `serde_json` and
      `schemars`, and check that each new `Cargo.lock` entry is at least seven days old

## 2. Report model and JSON

- [x] 2.1 Write `tests/json.rs` and `tests/data/example-report.json`, which cover the scenarios of
      the `report` spec, and see the refusal tests fail
- [x] 2.2 Implement the model, `Report::new` and `Report::to_json` in `src/model.rs` until
      `cargo test -p seizurecheck-report --test json` passes
- [x] 2.3 Add Failure, Warning, Fingerprint and Report to `CONTEXT.md`

## 3. Schema

- [x] 3.1 Write `tests/schema.rs` and see `checked_in_schema_matches_the_types` and the validity
      test fail
- [x] 3.2 Generate `schema/report.schema.json` and make the schema tests pass
- [x] 3.3 Write the records listed in `adr.md` and run `cargo xtask check-adr`

## 4. Finish

- [x] 4.1 Update `README.md` and the record index in `docs/README.md`
- [x] 4.2 Run `ci/run` until it prints "All checks passed."

## Workflow follow-up

- Archive this change in the same pull request: `openspec archive add-json-report --yes`
- Run `ci/run` again after archiving
