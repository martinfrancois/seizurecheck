# Design

## Context

dav1d checks at the end of each tile that the bits after its last symbol are a 1 followed by
zeros, but only when `strict_std_compliance` is set (`check_trailing_bits_after_symbol_coder` in
dav1d's `src/decode.c`). FFmpeg's libdav1d wrapper sets it from the codec context's `strict`
option. See proposal.md.

## Goals / Non-Goals

- Goal: a damaged AV1 file is refused where the format lets dav1d see the damage.
- Goal: no undamaged AV1 file is refused.
- Non-goal: other codecs. FFmpeg has no setting that finds the damage in them, and refusing them
  would refuse ordinary files; ADR 0202 leaves that to martinfrancois.

## Decisions

- `open_decoder` sets FFmpeg's `strict` option to `strict` for AV1 alone. Other decoders read the
  option too, the MPEG-1 and MPEG-2 decoder among them, and it found no damage in any other codec.
- The fixture `damaged-data-av1.ivf` is `av1.ivf` with one byte of its second frame inverted. It
  decodes to its end without strict mode, and stops after the first frame with it.

## Risks / Trade-offs

- Strict mode also refuses AV1 files that break other rules of the format, such as a set
  forbidden bit. Such a file is damaged or comes from a broken encoder.
- A change in the last bytes of a tile can still change the last symbols without moving their
  end: one copy in 520.
