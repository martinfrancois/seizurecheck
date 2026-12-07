# Tasks

## 1. Tests first

- [x] 1.1 Fourteen fixtures from `generate.sh` with their digests, and the decoder tests in
      `made_up_sets.rs` and `lossless.rs`, failing before the change
- [x] 1.2 The command tests in `reports.rs`: a verdict on the stream's own colours, and no verdict
      where the stream's own sets differ
- [x] 1.3 Unit tests in `h264.rs` for a made-up set that is replaced, used by a slice, kept by
      its picture parameter set, read behind start codes, and brought by a later configuration

## 2. Implementation

- [x] 2.1 The digests of the six made-up sets, and the description a made-up set keeps until a
      slice uses it, in `h264.rs`

## 3. Records

- [x] 3.1 ADR 0340, ADR 0192 marked as narrowed, `docs/README.md`, the limits page and the
      fixtures README

## Workflow follow-up

The change is archived in the same pull request.
