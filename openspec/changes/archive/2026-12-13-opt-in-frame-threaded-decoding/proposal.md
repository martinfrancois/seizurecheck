## Why

Once multi-core flash and pattern analysis outruns single-threaded H.264 decoding on 1080p video, keeping every decode strictly single-threaded leaves analysis workers idle.

## What Changes

Allow callers to opt into FFmpeg frame threading via `Options::decode_threads` for H.264, HEVC, VP9 and AV1 while keeping `1` as the default. The CLI enables 2 to 4 decoder threads when running with at least 4 worker threads and no time range, and automatically retries the run on one thread on any error or H.264 alternative transfer characteristics SEI message.

## Capabilities

### Modified Capabilities

- `decoding`

## Impact

Affects `seizurecheck-decode` (`Options::decode_threads`, `open_decoder`, H.264 packet checks) and `seizurecheck-cli` (`check_using` fallback). Undamaged and damaged files produce the exact same frames, verdicts and refusal positions as single-threaded decoding.
