## Decisions

Keep `Options::decode_threads = 1` as the default so direct library callers retain single-threaded behaviour. Enable FFmpeg frame threading only for H.264, HEVC, VP9 and AV1 when `decode_threads > 1`, refuse H.264 alternative transfer characteristics SEI messages while frame-threaded so the caller retries on one thread, and make `seizurecheck-cli` retry on one thread on any decode error.

## Verification

Run `frame_threaded_decoding_and_replay_seeking_match_single_threaded_decoding` in `crates/seizurecheck-decode/tests/decode/every_run.rs` and `damage_after_the_time_range_gets_the_same_verdict_in_every_run` in `crates/seizurecheck-cli/tests/time_range.rs`.
