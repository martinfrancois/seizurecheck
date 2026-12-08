# Tasks

## 1. Tests first

- [x] 1.1 `tests/flash/stated_viewing.rs`: windows of 468 by 351 and 416 by 416 on 508 and 509 by
      286 mm from 711 mm, 41,067 and 41,068 pixels under WCAG, 43,263 and 43,264 under Trace,
      bands of 84, 87, 88 and 96 rows, columns of 117 and 118, a square metre from 2 and 4 m, a
      field larger than the frame, a fine checkerboard from 2,860 mm; seen to fail before the code
- [x] 1.2 `tests/reports.rs`: the bands of 84 and 96 rows of issue 403 through the command, with
      and without the stated screen
- [x] 1.3 `tests/rule_set.rs`: each rule set's stated field and the fine pattern test's width

## 2. Implementation

- [x] 2.1 `StatedField` on `Region::Window` and `FinePatternTest`, `KNOWN_DISPLAY_FIELD` for WCAG,
      `SQUARE_OF_A_TEN_DEGREE_CIRCLE` for Trace; verified by the tests of group 1
- [x] 2.2 The interpretation `ten-degree-field-as-the-known-display-rectangle` and its row in ADR
      0165; verified by `the_record_gives_every_interpretation_the_class_the_code_gives_it`
- [x] 2.3 The help text for web content; verified by reading `seizurecheck --help`

## 3. Records and docs

- [x] 3.1 ADR 0367, the notes in ADR 0049 and ADR 0070, `docs/README.md`; verified by
      `cargo xtask check-adr`
- [x] 3.2 `docs/reading-the-output.md`, `docs/what-a-pass-does-not-cover.md`, the architecture
      page, the WCAG digest and `docs/what-makes-seizurecheck-different.md`; issue 612 filed

## Workflow follow-up

- The change is archived in the same pull request.
