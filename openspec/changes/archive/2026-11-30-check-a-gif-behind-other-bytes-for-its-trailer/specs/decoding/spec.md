## ADDED Requirements

### Requirement: A GIF behind other bytes is checked for its trailer from its signature

Where FFmpeg reads a GIF whose signature other bytes stand before, such as an ID3 tag, the
decoder SHALL read the blocks of the GIF from the first `GIF87a` or `GIF89a` in the file, as
FFmpeg's GIF reader does, and SHALL end with a damage error where they run to the end of the file
without the trailer. Why:
`docs/adr/0312-a-gif-behind-other-bytes-is-checked-for-its-trailer-from-its-signature.md`.

#### Scenario: A GIF without its trailer behind an ID3 tag

- **WHEN** `damaged-gif-without-its-trailer-behind-an-id3-tag.gif`, a GIF of 3 frames without its
  trailer behind an empty ID3v2.4 tag of 10 bytes, is decoded
- **THEN** decoding ends with a damage error that names the missing trailer, after the 3 frames

#### Scenario: A complete GIF behind an ID3 tag

- **WHEN** `gif-transparent-behind-an-id3-tag.gif`, `gif-transparent.gif` behind the same tag, is
  decoded
- **THEN** it yields the 3 frames of `gif-transparent.gif` and no error
