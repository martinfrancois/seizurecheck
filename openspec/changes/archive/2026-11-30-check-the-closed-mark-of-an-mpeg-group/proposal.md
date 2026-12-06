# Proposal

## Why

When an MPEG-1 or MPEG-2 stream starts with an I picture and B pictures in a group marked
`closed_gop`, FFmpeg decodes those B pictures with a grey frame in place of the picture before
the group. seizurecheck took the
mark at its word (ADR 0186) and listed `closed-gop-flag-taken-at-its-word` in every verdict on
such a stream. Where the mark is false, the verdict was on pictures that are partly grey
([issue 136](https://github.com/martinfrancois/seizurecheck/issues/136)).

## What Changes

- The decoder asks FFmpeg for the motion vectors of MPEG-1 and MPEG-2 frames and refuses a
  stream as damaged when a B picture FFmpeg decoded with the grey frame has a macroblock that
  predicts from it.
- A stream whose B pictures predict backward only gets its verdict with no interpretation about
  the mark: reports no longer carry the interpretation `closed-gop-flag-taken-at-its-word`.
- **BREAKING** for callers of the library: `Notes::closed_gop_pictures` of `seizurecheck-decode` is
  removed.
- The row "The closed_gop mark of an MPEG stream" leaves the limits page.
- Seven new fixtures with a true and a false mark, in MPEG-1, MPEG-2 and interlaced MPEG-2 with
  field prediction, and in MPEG-2 with a false mark that only B5 breaks, three MPEG-2 files in MP4
  whose edit list starts after the first picture shown, an MPEG-1 stream whose first B picture is
  written by hand as intra macroblocks only, and the earlier fixture with a false mark renamed as
  damaged.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: B pictures before the second reference picture of a stream in a closed group are
  checked against the mark.
- `command-line`: the interpretation that listed B pictures decoded on the word of a closed group
  is removed.

## Impact

- `seizurecheck-decode`: the decoder of MPEG video, the notes (`closed_gop_pictures` removed), the
  fixtures and their digests.
- `seizurecheck-cli`: the interpretation and its words.
- Docs: ADR 0299, the narrowing line in ADR 0186, the docs index, the limits page, the research
  page on FFmpeg's MPEG samples, the fixtures README.
- No analysis version or schema version changes: an interpretation id leaves the reports of the
  few streams it concerned, which now either have no such interpretation or get no verdict.
