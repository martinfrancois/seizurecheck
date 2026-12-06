# Tasks

## 1. Frame and colour description

- [x] 1.1 Write `crates/seizurecheck-core/tests/frame.rs`, one test per scenario of the `frame-input`
      spec, and see each fail against a stub
- [x] 1.2 Implement `colour` and `frame` until `cargo test -p seizurecheck-core --test frame` passes

## 2. Colour conversion

- [x] 2.1 Compute expected R'G'B' values for each matrix and range with exact fractions outside
      the code base, write `crates/seizurecheck-core/tests/conversion.rs`, and see it fail against a
      stub
- [x] 2.2 Implement `conversion` until `cargo test -p seizurecheck-core --test conversion` passes
- [x] 2.3 Write the decision records on chroma repetition and on the form of the conversion, and
      run `cargo xtask check-adr`

## 3. Photometry

- [x] 3.1 Compute the tables with 60-digit decimal arithmetic outside the code base, and write
      `tests/photometry_tables.rs` with the SHA3-256 digest of all 54 tables
- [x] 3.2 Write `tests/photometry.rs` with code values on both sides of 20 and 160 cd/m2 for each
      model, red shares on both sides of 0.8, and chromaticity distances on both sides of 0.2, and
      see it fail against a stub
- [x] 3.3 Write `tests/photometry_prototype.rs` against 1,000 colours measured by the Python
      prototype, stored in `tests/fixtures/prototype_srgb_8bit.csv`
- [x] 3.4 Add `libm` and `sha3` as `docs/agents/dependencies.md` asks, and implement `photometry`
      until `cargo test -p seizurecheck-core` passes
- [x] 3.5 Write the decision records on the luminance weights and the chromaticity matrix, and on
      how a frame holds its samples, and run `cargo xtask check-adr`

## 4. Documents

- [x] 4.1 Update `README.md`, the crate documentation, `CONTEXT.md` and
      `docs/agents/rust-style.md` to say what exists now, and check each against the code
- [x] 4.2 Correct the worked example of `docs/architecture/analysis-model.md` to the values the
      tests pin, and check the page against `tests/photometry.rs`

## 5. Finish

- [x] 5.1 Run `ci/run` until it prints "All checks passed."

## Workflow follow-up

- Archive this change in the same pull request: `openspec archive add-frame-and-sdr-photometry --yes`
- Run `ci/run` again after archiving
