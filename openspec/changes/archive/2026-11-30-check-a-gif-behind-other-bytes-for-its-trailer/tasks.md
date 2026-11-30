# Tasks

## 1. Tests first

- [x] 1.1 Fixtures `gif-transparent-behind-an-id3-tag.gif` and
      `damaged-gif-without-its-trailer-behind-an-id3-tag.gif` from `generate.sh`, their digests,
      and the decoder tests in `stated_length.rs`
- [x] 1.2 A unit test of where the blocks of a GIF behind other bytes are read from

## 2. Implementation

- [x] 2.1 `plays::gif_end` and `plays::first_gif_signature`, called by `plays::gif_statement`

## 3. Records

- [x] 3.1 ADR 0312, the note in ADR 0304, `docs/README.md` and the fixtures README

## Workflow follow-up

The change is archived in the same pull request.
