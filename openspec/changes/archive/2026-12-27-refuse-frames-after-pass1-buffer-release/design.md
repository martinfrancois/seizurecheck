# Design

## Context

`ParallelAnalyzer` exposes explicit Pass-1 buffer-release methods (`release_flash_on_feed_end`,
`release_pass1_flash_buffers`, `release_pass1_buffers_if_ready`) and post-feed replay entry points
(`replay_recent`, `replay_recent_arc`, `replay_stretches`, `replay_parallel`,
`replay_parallel_with_pictures`) that free Pass-1 flash/batch buffers or finalize deferred
red-share planning. Once any of these has run on an analyzer, the Pass-1 flash and deferred
red-share state is no longer valid for new frames.

## Goals / Non-Goals

- Reject any frame offered after Pass-1 ends or releases buffers with a deterministic, non-content
  error (`AnalysisError::Pass1BuffersReleased`).
- Preserve empty `feed` calls, replay methods, and `finish` after release.
- Keep `release_flash_on_feed_end` one-shot so an empty feed clears the armed flag without ending
  the first reading of the video.
- No change to single-stream verdicts, report formats, or memory peaks.

## Decisions

Store one `pass1_released: bool` mark directly on `Analyzer`. Set it at the start of
`release_pass1_flash_only` and `release_pass1_buffers` (before freeing any buffer or draining
async pattern bounds, so a panic or early thread-start failure cannot skip the mark) and at the
start of every post-feed `ParallelAnalyzer` method (`replay_recent`, `replay_recent_arc`,
`replay_stretches`, `replay_parallel_inner`, `release_pass1_flash_buffers`,
`release_pass1_buffers_if_ready`), even when `replay_parallel` or `release_pass1_buffers_if_ready`
returns `false`. Check the mark in `Analyzer::push`, `Analyzer::offer`, and
`ParallelAnalyzer::feed_using`.

## Risks / Trade-offs

Any library caller that previously called `replay_stretches` or `release_pass1_buffers_if_ready`
mid-stream and fed more frames afterwards will now receive `AnalysisError::Pass1BuffersReleased`
instead of silently corrupting flash or red-share results. No test or caller in the workspace feeds
after any post-feed method.
