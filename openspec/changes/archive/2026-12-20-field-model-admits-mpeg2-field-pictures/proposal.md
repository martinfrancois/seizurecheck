## Why

MPEG-2 broadcast and camera streams often code each interlaced frame as two field pictures.
ADR 0307 let seizurecheck decode those frames when one packet holds both fields, but the field
model of ADR 0264 still refused them because the MPEG-2 presentation proof only admitted frame
pictures. A flash confined to one field of a field-picture stream therefore went unmeasured.

## What Changes

- Admit frames coded as pairs of MPEG-2 field pictures to the field model in transport streams,
  MXF and MOV, taking the field order from the parity of the first coded field picture.
- Clear the presentation proof if either field has a non-zero pan-scan offset or, in 4:2:0,
  a `chroma_420_type` flag that disagrees with `progressive_frame`.
- Pair frame-picture and field-picture one-field flash fixtures in both field orders (TFF and BFF)
  and verify matching field sampling and flash failures under the default CLI command.
- Keep streams without container timing (such as raw `.m2v` elementary streams) on stored frames
  with `fields_not_measured`.
- Keep MPEG program streams of field pictures on stored frames too. The program clock counts
  frames, and each field picture can start a timed packet of its own.
- Give a program stream's PES time only to the picture that starts first in the packet's
  payload. FFmpeg gives the time of a packet that starts with a second field picture to the
  next frame, which would stop the field pass before the frames shown ahead of the field pair.
- Raise all six analysis versions, since a field-picture stream can now fail on a flash in its
  fields.

## Capabilities

### Modified Capabilities
- `command-line`: update the field-model domain scenario for MPEG-2 field pictures in timed
  containers versus elementary streams without container timing.
- `field-presentation`: admit MPEG-2 field pictures in TS, MXF and MOV with first-field parity
  and checks on both fields for pan-scan offsets and 4:2:0 chroma layout.

## Impact

- `crates/seizurecheck-decode/src/mpeg_video.rs`, `crates/seizurecheck-decode/src/ffi/mod.rs` and
  `crates/seizurecheck-decode/src/ffi/program.rs`
- the six rule sets in `crates/seizurecheck-core/src/rule_set/`, their pinned results and
  `docs/reference-set/real-footage-results.toml`
- `crates/seizurecheck-decode/tests/support/field_pictures.rs`, `tests/fixtures/generate.sh`,
  `tests/fixtures/README.md`, `tests/decode/presentation.rs`
- `crates/seizurecheck-cli/tests/cli.rs` and `tests/reports.rs`
- `docs/adr/0414-the-field-model-admits-mpeg-2-field-pictures.md`, `docs/adr/0264-*.md`,
  `docs/adr/0307-*.md`, `docs/adr/0364-*.md`, `docs/adr/0368-*.md`, `docs/README.md`,
  `docs/reading-the-output.md` and `docs/what-a-pass-does-not-cover.md`
