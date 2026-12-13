## 1. Opt-in frame-threaded decoding with single-thread fallback

- [x] 1.1 Add `Options::decode_threads` (default `1`) and allowlist H.264, HEVC, VP9 and AV1 for FFmpeg frame threads.
- [x] 1.2 Refuse H.264 alternative transfer characteristics SEI under frame threading and fall back to one thread in the CLI on any error.
- [x] 1.3 Verify frame-threaded parity and deterministic refusal behaviour in decode and CLI tests.
- [x] 1.4 Record ADR 0395 and update `openspec/specs/decoding/spec.md`.
