# Tasks

## 1. Tests first

- [x] 1.1 `IDENTIFIERS`, `an_unknown_rule_set_lists_the_known_identifiers`,
      `an_empty_identifier_is_refused_as_such` and `an_identifier_is_read_in_upper_and_lower_case` in
      `crates/seizurecheck-cli/tests/cli.rs`

## 2. Implementation

- [x] 2.1 `RuleSetId::as_str` and `--rule-set` with its refusals
- [x] 2.2 `schema_version` 3.0, the schema and the example reports
- [x] 2.3 The recorded results

## 3. Records and docs

- [x] 3.1 ADR 0523, the note in ADR 0106 and the index
- [x] 3.2 `CONTEXT.md`, the README and the guides
- [x] 3.3 The affected tests and `openspec validate --strict` pass

## Workflow follow-up

- Archive the change in the same pull request, then run the full `ci/run`.
