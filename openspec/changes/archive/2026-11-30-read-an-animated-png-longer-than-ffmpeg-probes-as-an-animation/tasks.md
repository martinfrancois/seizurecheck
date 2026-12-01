# Tasks

## 1. Tests first

- [x] 1.1 Fixtures `apng-with-a-text-chunk-longer-than-ffmpeg-probes.apng` and
      `apng-with-a-text-chunk-longer-than-ffmpeg-probes-written-twice.apng` from `generate.sh`,
      their digests, and the decoder tests in `images.rs` and `lossless.rs`
- [x] 1.2 A command-line test that both files get the verdict of `apng-rgba-8.apng`
- [x] 1.3 Unit tests of the probe in `apng.rs`

## 2. Implementation

- [x] 2.1 `apng::is_animated`, and the APNG reader in `ffi::open_input` for a file that passes

## 3. Versions and records

- [x] 3.1 Every rule set's analysis version, the pinned result digests and the smoke test's
      report digest
- [x] 3.2 ADR 0313 and `docs/README.md`

## Workflow follow-up

The change is archived in the same pull request.
