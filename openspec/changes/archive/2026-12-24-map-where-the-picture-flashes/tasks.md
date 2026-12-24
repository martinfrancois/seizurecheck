# Tasks

## 1. Tests first

- [x] 1.1 `crates/seizurecheck-core/tests/flash/flash_map.rs`: a flash confined to one corner, red
      flashes, steps in one direction, a video without transitions, a time range
- [x] 1.2 Each form of the count against a count pixel by pixel, and the parallel analysis against the
      analysis frame by frame
- [x] 1.3 The report's tests: the map of a failing rule set, none without transitions, a grid that does
      not fit, the joined maps and the contrast

## 2. Implementation

- [x] 2.1 The tally in the core; verified by 1.1 and 1.2
- [x] 2.2 The model, the schema and the page; verified by 1.3
- [x] 2.3 The frame of the maps, the mapping and the memory estimate in the command

## 3. Records and docs

- [x] 3.1 ADR 0591 with the measurements; verified by `cargo xtask check-adr`
- [x] 3.2 `README.md`, `CONTEXT.md` and `docs/reading-the-output.md`

## Workflow follow-up

- The change is archived in the same pull request.
