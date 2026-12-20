## 1. Field model support for MPEG-2 field pictures

- [x] 1.1 Derive `FieldOrder` from the first coded field picture's parity in `Block::presentation` and admit field-picture frames in `Syntax::packet`.
- [x] 1.2 Check both fields for pan-scan offsets and 4:2:0 chroma layout, clear `presentation` when either check fails, and test each failure on the second field alone.
- [x] 1.3 Add paired TFF and BFF one-field flash fixtures and verify matching CLI reports without a presentation override, plus TS/MXF/MOV decode checks and the raw `.m2v` timing-limit test.
- [x] 1.4 Record ADR 0414, mark ADR 0264, ADR 0307 and ADR 0368 as narrowed, update ADR 0364's test reference and describe the timing limit in both reader guides.
- [x] 1.5 Update `docs/README.md`, `openspec/specs/command-line/spec.md` and `openspec/specs/field-presentation/spec.md`.
- [x] 1.6 Stop the program clock at a frame coded as two field pictures, test it in `ffi/program.rs` and the CLI, and record the limit in ADR 0414.
- [x] 1.7 Raise all six analysis versions, update the pinned results and re-record the real-footage results.
- [x] 1.8 Give a program stream's PES time only to the first picture in its payload, clear it from a frame that does not own it, and test the payload reader in `ffi/pes.rs`.
