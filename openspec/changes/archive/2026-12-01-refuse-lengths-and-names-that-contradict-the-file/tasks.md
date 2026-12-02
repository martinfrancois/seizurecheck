# Tasks

## 1. Tests first

- [x] 1.1 Twenty fixtures from `generate.sh` and their digests, and the decoder tests in
      `contradictions.rs`, failing before the change
- [x] 1.2 `damaged-gif-behind-an-id3-tag.gif` in place of the two ID3 fixtures, and its test in
      `contradictions.rs`
- [x] 1.3 Unit tests of the AVI and MXF walks and of the GIF signature

## 2. Implementation

- [x] 2.1 `avi_indexes::contradiction`, `mxf::contradiction` and `Tail` in `ffi/mod.rs`
- [x] 2.2 The missing-feature line in `ffi/log.rs`
- [x] 2.3 `plays::gif_statement`

## 3. Records

- [x] 3.1 ADR 0319, ADR 0320, ADR 0312 marked as superseded, `docs/README.md`, the limits page and the
      fixtures README
- [x] 3.2 The 419 valid files of the evaluation decoded with the final code

## Workflow follow-up

The change is archived in the same pull request.
