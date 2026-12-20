## 1. Field model support for MPEG-2 field pictures

- [x] 1.1 Derive `FieldOrder` from the first coded field picture's parity in `Block::presentation` and admit field-picture frames in `Syntax::packet`.
- [x] 1.2 Return the second field picture's `centered` flag from `Syntax::field_pictures`, clear `presentation` when false, and add a decode unit test for a second-field pan-scan offset.
- [x] 1.3 Add paired TFF and BFF one-field flash fixtures and verify matching CLI reports without a presentation override, plus TS/MXF/MOV decode checks and the raw `.m2v` timing-limit test.
- [x] 1.4 Record ADR 0414, add narrowed-by notes to ADR 0264 and ADR 0307, update `docs/README.md`, and update `openspec/specs/command-line/spec.md` and `openspec/specs/field-presentation/spec.md`.
