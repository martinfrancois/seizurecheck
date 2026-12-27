# Tasks

## 1. Refuse frames after state release or replay start

- [x] 1.1 Add unit tests covering frame rejection after `release_flash_on_feed_end`, `release_pass1_flash_buffers`, `release_pass1_buffers_if_ready`, `replay_parallel`, `replay_parallel_with_pictures`, and `replay_stretches` (including 8-bit Ofcom deferred red-share and false-returning entry points), plus `NoVerdict` exit-code classification; verify they fail before the guard and pass afterwards.
- [x] 1.2 Add `AnalysisError::Pass1BuffersReleased`, set `Analyzer::pass1_released` before release and at every post-feed entry point, guard `Analyzer::push`, `Analyzer::offer` and `ParallelAnalyzer::feed_using`, and document the error on `ParallelAnalyzer::feed` and the release/replay methods; verify with `cargo test` and `cargo clippy --all-targets -- -D warnings`.
- [x] 1.3 Validate the active OpenSpec change with `ci/run openspec validate refuse-frames-after-pass1-buffer-release --strict`.

## Workflow follow-up

- Archive the change with `ci/run openspec archive refuse-frames-after-pass1-buffer-release --yes`.
- Run `ci/run openspec validate --all --strict`, `cargo xtask check-adr`, `cargo xtask check-wording`, and affected tests on the archived tree.
