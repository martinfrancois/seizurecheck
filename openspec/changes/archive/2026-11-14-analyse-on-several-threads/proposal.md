# Proposal

## Why

The analysis ran on one thread, and the command decoded and analysed one after the other. A
1920 by 1080 video under all six rule sets ran at 2 to 40 frames per second on a 24-core machine
that sat mostly idle. Most of the work is on each pixel on its own and can run on several threads
at once.

## What Changes

- `Analyzer::with_threads` splits the conversion to R'G'B', photometry, the detection of
  luminance and red transitions, the run rings of counting and the flash area of the whole frame
  over the threads asked for, in fixed bands of 16 rows. Every
  result is the same for every number of threads. `Analyzer::new` keeps working on the calling
  thread alone.
- The command takes `--threads N`, a whole number above 0. Without it, it uses one thread per
  processor the system offers.
- The command decodes on a thread of its own, with at most two decoded frames waiting for the
  analysis and a third in the decoder.
- `AnalysisError` gains `ThreadsNotStarted`, for a system that does not start the threads.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: results are the same for every number of threads.
- `command-line`: the `--threads` option and its default.

## Impact

- `crates/seizurecheck-core`: the bands module, the stages that run on bands, the new error and the
  `with_threads` method. New dependency `rayon` with `rayon-core`, `crossbeam-deque`,
  `crossbeam-epoch`, `crossbeam-utils` and `either`.
- `crates/seizurecheck-cli`: the option and the decoding thread.
- `release/THIRD-PARTY.txt`, `docs/performance.md`, ADR 0124 and ADR 0125.
