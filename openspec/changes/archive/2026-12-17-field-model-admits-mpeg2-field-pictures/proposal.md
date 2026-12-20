## Why

MPEG-2 broadcast and camera streams often code each interlaced frame as two field pictures.
ADR 0307 let seizurecheck decode those frames when one packet holds both fields, but the field
model of ADR 0264 still refused them because the MPEG-2 presentation proof only admitted frame
pictures. A flash confined to one field of a field-picture stream therefore went unmeasured.

## What Changes

- Admit frames coded as pairs of MPEG-2 field pictures to the field model in transport streams,
  MXF and MOV, taking the field order from the parity of the first coded field picture.
- Return the second field picture's `centered` flag from `field_pictures()` and clear the
  presentation proof when a non-zero pan-scan offset appears on either field.
- Pair frame-picture and field-picture one-field flash fixtures in both field orders (TFF and BFF)
  and verify matching field sampling and flash failures under the default CLI command.
- Keep streams without container timing (such as raw `.m2v` elementary streams) on stored frames
  with `fields_not_measured`.

## Capabilities

### Modified Capabilities
- `command-line`: update the field-model domain scenario for MPEG-2 field pictures in timed
  containers versus elementary streams without container timing.
- `field-presentation`: admit MPEG-2 field pictures in TS, MXF and MOV with first-field parity
  and centered display check on both fields.

## Impact

- `crates/seizurecheck-decode/src/mpeg_video.rs` and `crates/seizurecheck-decode/src/ffi/mod.rs`
- `crates/seizurecheck-decode/tests/support/field_pictures.rs`, `tests/fixtures/generate.sh`,
  `tests/fixtures/README.md`, `tests/decode/presentation.rs`
- `crates/seizurecheck-cli/tests/cli.rs` and `tests/reports.rs`
- `docs/adr/0414-the-field-model-admits-mpeg-2-field-pictures.md`, `docs/adr/0264-*.md`,
  `docs/adr/0307-*.md`, `docs/README.md`
