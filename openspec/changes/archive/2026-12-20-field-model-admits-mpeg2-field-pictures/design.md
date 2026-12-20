## Context

`Syntax::packet` in `crates/seizurecheck-decode/src/mpeg_video.rs` previously required
`first_field.is_none()` before calling `Block::presentation(coding)`, rejecting all MPEG-2 field
pictures from the field model.

## Decisions

1. Derive `FieldOrder` from `coding.field` (`Parity::Top` -> `TopFieldFirst`, `Parity::Bottom` ->
   `BottomFieldFirst`) when the frame is coded as two field pictures, matching M2 6.1.1.4.1.
2. Have `Syntax::field_pictures` return whether the second field picture passes the same checks
   as the first. Each picture must be centered and, in 4:2:0, its `chroma_420_type` must match
   `progressive_frame`. A failed check clears `presentation` in `Syntax::packet` and leaves the
   frame available for the stored-picture measurement.
3. Add deterministic 160x64 25 fps top-field 40%-area white-patch field-picture fixtures in both
   TFF and BFF orders (`mpeg2-field-pictures-field-patch-{tff,bff}.{m2v,ts}`) to verify parity with
   the frame-coded `mpeg2-field-patch-{tff,bff}.ts` fixtures.
