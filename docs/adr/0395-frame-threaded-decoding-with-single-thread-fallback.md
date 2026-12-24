---
status: accepted
date: 2026-12-13
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Frame-threaded decoding with single-thread fallback

Narrowed by [ADR 0603](0603-prores-decodes-on-several-threads-when-their-pictures-fit.md):
ProRes decodes on several threads too, where the memory holds their pictures.

## Context and Problem Statement

[ADR 0200](0200-the-decoder-runs-on-one-thread.md) held FFmpeg to one decoder thread because frame
threads make damage logs depend on thread scheduling and because one thread was faster than the
analysis at the time. Once band-parallel flash analysis and asynchronous pattern bounds overtake a
single H.264 decoder thread on 1080p video, single-threaded decoding leaves analysis workers idle
waiting for frames. How can decoding use multiple threads on undamaged video without changing any
refusal, frame count, time-range outcome or H.264 alternative transfer check?

## Decision Drivers

* Every undamaged file produces the exact same frames, timestamps, notes and verdicts as on one
  thread.
* Every damaged file, refusal and time-range boundary reports the exact same frame, byte and error
  message as on one thread.
* H.264 alternative transfer characteristics messages stay deterministic
  ([ADR 0201](0201-every-coded-video-sequence-carries-the-alternative-transfer-message-and-an-unspecified-one-counts.md)).
* `seizurecheck-decode` keeps one thread as its safe default for direct library callers.

## Considered Options

* Opt-in frame threads for H.264, HEVC, VP9 and AV1 with automatic single-thread retry on error
* Keep one decoder thread always
* Enable frame threads unconditionally without retry

## Decision Outcome

Chosen option: "Opt-in frame threads for H.264, HEVC, VP9 and AV1 with automatic single-thread
retry on error", because undamaged files in the four main broadcast and web codecs decode at full
speed while any refusal or H.264 alternative transfer message replays cleanly on one thread.

`Options::decode_threads` defaults to `1`. When a caller requests more than one thread and the
stream codec is H.264, HEVC, VP9 or AV1, `open_decoder` enables FFmpeg frame threading while
preserving bit-exact flags and crop settings. All other codecs stay on one thread. If an H.264
stream carries an alternative transfer characteristics SEI message under frame threading, the
decoder returns an immediate refusal so the caller retries on one thread.

In `seizurecheck-cli`, `check` selects 2 to 5 decoder threads (`(threads / 4).clamp(2, 5)`)
when running with at least 4 worker threads and no `--from`/`--to` time range. During parallel
pattern replay, `replay_decode_threads` selects up to 4 decoder threads when multiple stretch
readers run concurrently and up to 8 when a single replay reader runs solo, clamped to the
configured worker ceiling (preserving single-threaded mode when `--threads 1` or a time range is
used). If opening, reading the first frame, decoding or checking for deferred errors fails with
`decode_threads > 1`, the CLI discards the state and reruns `check_using` with `decode_threads = 1`.

### Consequences

* Good, because H.264, HEVC, VP9 and AV1 decoding keeps pace with multi-core analysis on feature
  films.
* Good, because any damaged file, refused layout or time-range edge case produces the exact same
  error and frame position as single-threaded decoding.
* Neutral, because direct callers of `seizurecheck-decode` keep single-threaded behaviour unless
  they explicitly set `Options::decode_threads`.
* Bad, because a damaged file in one of the four codecs is opened twice when checked through the
  CLI with at least 4 threads and no time range.

### Confirmation

Run `frame_threaded_decoding_and_replay_seeking_match_single_threaded_decoding` in
`crates/seizurecheck-decode/tests/decode/every_run.rs` and
`damage_after_the_time_range_gets_the_same_verdict_in_every_run` in
`crates/seizurecheck-cli/tests/time_range.rs`.

## Pros and Cons of the Options

### Opt-in frame threads for H.264, HEVC, VP9 and AV1 with automatic single-thread retry on error

Enable FFmpeg frame threading only for callers that opt in on the four main codecs, and restart the
run on one thread whenever any error or H.264 alternative transfer message occurs.

* Good, because undamaged inputs decode in parallel while preserving single-threaded error semantics.
* Good, because the codec allowlist excludes formats with known multi-thread quirks such as VVC and
  Theora.
* Bad, because error paths pay a single-thread retry.

### Keep one decoder thread always

Hold FFmpeg to one thread for every codec and every caller, as ADR 0200 set.

* Good, because only one decode path exists.
* Bad, because a single H.264 decoder thread bottlenecks 1080p analysis once flash and pattern
  stages scale across cores.

### Enable frame threads unconditionally without retry

Run FFmpeg frame threads for all inputs without replaying errors on one thread.

* Good, because undamaged files decode quickly with no retry logic.
* Bad, because damaged files and `--to` time ranges become non-deterministic across runs, breaking
  the guarantees of ADR 0200.
