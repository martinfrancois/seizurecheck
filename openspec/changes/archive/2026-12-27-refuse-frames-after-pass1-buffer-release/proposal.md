# Proposal

## Why

Releasing Pass-1 flash and batch buffers early or entering post-feed replay planning empties state
that flash counting and deferred red-share detection depend on. If a library caller offers more
frames afterwards, counters could reallocate zeroed rings or skip red-share checks and turn a fail
into a pass without reporting an error.

## What Changes

- Add `AnalysisError::Pass1BuffersReleased` (classified as a caller error, not about the video's
  content, so the command maps it to exit code 3 rather than blaming the file).
- Mark the first reading of the video as ended across every release and post-feed replay entry
  point (`release_flash_on_feed_end` on a non-empty feed, `release_pass1_flash_buffers`,
  `release_pass1_buffers_if_ready`, `replay_recent`, `replay_recent_arc`, `replay_stretches`,
  `replay_parallel` and `replay_parallel_with_pictures`), refusing any frame offered afterwards
  while keeping empty feeds, replay and finishing working.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: add a requirement that offering a frame after the analysis has released its
  state or started a replay returns `Pass1BuffersReleased` (not about the video's content) while
  empty feeds and post-feed replay and finishing continue to work.

## Impact

`crates/seizurecheck-core` (`analysis.rs`, `analysis/setup.rs`, `analysis/parallel.rs`,
`analysis/result.rs`) and `crates/seizurecheck-cli` (`no_verdict.rs` test coverage). Verdicts for
valid single-stream runs are unchanged.
