# Tasks

## 1. Tests first

- [x] 1.1 Unit tests of the parser in `mpeg_video.rs`: pairs inside the set, pairs that are not
      the fields of one frame, the flags, the slices and the zero bytes of field pictures
- [x] 1.2 A writer of field picture streams with the frames the standard gives,
      `tests/support/field_pictures.rs`, its 23 fixtures and the decoder tests in
      `tests/decode/field_pictures.rs`
- [x] 1.3 The unit test of a recording that stops inside its last frame in `stuffing.rs`

## 2. Implementation

- [x] 2.1 `Syntax::field_pictures`, the field arm of `picture_coding_extension` and what may
      follow the slices of a first field picture in `slices`
- [x] 2.2 The FFmpeg build with the field picture patch in `ffmpeg-pin.toml`

## 3. Records

- [x] 3.1 ADR 0307, the note in ADR 0186, `docs/README.md`, `CONTEXT.md`, the page of the
      samples of FFmpeg's test suite and the fixtures README

## Workflow follow-up

The change is archived in the same pull request.
