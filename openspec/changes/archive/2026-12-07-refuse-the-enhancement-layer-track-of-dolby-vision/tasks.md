# Tasks

## 1. Tests first

- [x] 1.1 Four Matroska fixtures from `generate.sh` with their digests, and the decoder tests
      in `dolby_vision.rs` and `lossless.rs`
- [x] 1.2 The test in `ffi/mod.rs` that opens each track of the two files that hold the same
      tracks in either order

## 2. Implementation

- [x] 2.1 The check of FFmpeg's Dolby Vision stream groups when a file opens
- [x] 2.2 `cargo test -p seizurecheck-decode` and `openspec validate --all --strict` on the
      active change

## 3. Records

- [x] 3.1 ADR 0343, ADR 0342 marked as narrowed, `docs/README.md`, the limits page and the
      fixtures README

## Workflow follow-up

The change is archived in the same pull request, and the complete `ci/run` follows the archive.
