# Tasks

## 1. Tests first

- [x] 1.1 Command tests in `crates/seizurecheck-cli/tests/reports.rs` on animated PNGs with a
      `gAMA` chunk FFmpeg names no transfer function for, failing before the change
- [x] 1.2 Unit tests in `crates/seizurecheck-decode/src/png.rs` for where a `gAMA` chunk counts
- [x] 1.3 Eleven fixtures from `generate.sh` with their lines in `digests.txt`, and the decoder
      tests that name them

## 2. Implementation

- [x] 2.1 `stated_gamma`, `AnimationGamma`, the gamma of `ColourChunks` and the side of the
      picture data in its comparison in `png.rs`
- [x] 2.2 The packet rule for animated PNG and the check of each frame's transfer tag in
      `ffi/mod.rs`

## 3. Records

- [x] 3.1 ADR 0346, the notes in ADR 0332, ADR 0196 and ADR 0075, `docs/README.md`
- [x] 3.2 The analysis model, the page of what a pass does not cover, issue 521
