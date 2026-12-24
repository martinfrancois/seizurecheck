# Tasks

## 1. Tests first

- [x] 1.1 `crates/seizurecheck-core/tests/pattern/distance_range.rs`: a pattern that both ends pass
      and the range fails, and the interpretation
- [x] 1.2 `crates/seizurecheck-core/tests/flash/stated_viewing.rs`: the windows of both ends, a flash
      only the farthest end fails, one only a distance between the ends fails, and refused ranges
- [x] 1.3 The command's and the report's tests: the parser, the summary, the JSON fields and the two
      figures of a stripe period

## 2. Implementation

- [x] 2.1 `Distance`, the windows and the band in the core; verified by 1.1 and 1.2
- [x] 2.2 The parser, the mapping, the report's field and words; verified by 1.3

## 3. Records and docs

- [x] 3.1 ADR 0590, the note in ADR 0070, the rows in ADR 0165 and `docs/README.md`; verified by
      `cargo xtask check-adr`
- [x] 3.2 `README.md`, `CONTEXT.md`, `docs/reading-the-output.md`,
      `docs/what-a-pass-does-not-cover.md` and the two model pages

## Workflow follow-up

- The change is archived in the same pull request.
