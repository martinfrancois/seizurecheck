# Tasks

## 1. Tests first

- [x] 1.1 Add `a_range_that_starts_inside_a_scene_change_failure_reports_its_scene_changes` to
      `crates/seizurecheck-core/tests/flash/time_range.rs` and see it fail with an area of 0
- [x] 1.2 Add `a_scene_change_failure_that_starts_before_the_range_keeps_the_area_of_its_scene_changes`
      to `crates/seizurecheck-cli/tests/time_range.rs`, which reads the summary, the JSON and the HTML
      report of `--from 4.7 --to 8`, and see it fail

## 2. Analysis

- [x] 2.1 Keep the largest scene change since the count went over the limit in `SceneState` and
      give it as the area of each frame over the limit
- [x] 2.2 Run the time-range, NHK/JBA and digest tests of `seizurecheck-core` and the CLI tests

## 3. Decision record

- [x] 3.1 Write ADR 0173 and run `cargo xtask check-adr`

## 4. Finish

- [x] 4.1 Archive this change and run `ci/run` until it prints "All checks passed."
