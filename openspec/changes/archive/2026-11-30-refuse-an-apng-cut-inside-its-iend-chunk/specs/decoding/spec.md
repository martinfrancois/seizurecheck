## MODIFIED Requirements

### Requirement: A GIF or APNG file without the mark that ends it

Where decoding reaches the end of a file whose end seizurecheck read when it opened it, decoding
SHALL end with a damage error if the blocks of a GIF starting with its signature run to that
end without the trailer (GIF89a, section 27), or the chunks of an animated APNG do not end at a
complete `IEND` chunk (PNG Third Edition, 11.2.4). Bytes after the mark SHALL NOT count as a
cut. Why:
`docs/adr/0304-a-gif-without-its-trailer-and-an-animated-png-without-its-iend-chunk-are-refused-as-cut.md`.

#### Scenario: A GIF without its trailer

- **WHEN** a GIF of 3 frames is cut before its trailer, or before the graphic control extension
  of its last image
- **THEN** decoding ends with a damage error that names the missing trailer, after the frames
  before the cut

#### Scenario: An APNG file without its IEND chunk

- **WHEN** `damaged-apng-without-its-end.apng`, `damaged-apng-cut-before-its-last-frame.apng` or
  `damaged-apng-cut-between-the-chunks-of-its-last-frame.apng` is decoded: an APNG file cut before
  its `IEND` chunk, before the `fcTL` chunk of its last frame, or between two data chunks of its
  last frame
- **THEN** decoding ends with a damage error that names the missing `IEND` chunk, after the frames
  FFmpeg reads

#### Scenario: An APNG file cut inside its IEND chunk

- **WHEN** `damaged-apng-cut-inside-its-iend-chunk.apng`, the APNG file of 3 frames
  `apng-frames-of-two-chunks.apng` cut 1 byte before its end, inside the CRC of its `IEND`
  chunk, is decoded
- **THEN** decoding ends with a damage error that names the missing `IEND` chunk, after the 3
  frames

#### Scenario: An APNG file with a data chunk named IEND

- **WHEN** `damaged-apng-with-a-data-chunk-named-iend.apng`, `apng-frames-of-two-chunks.apng` with
  the type of the second data chunk of its last frame changed to `IEND`, is decoded
- **THEN** decoding ends with a damage error that names the missing `IEND` chunk, after the 3
  frames FFmpeg reads

#### Scenario: An APNG file with an empty chunk named IEND before its last frame

- **WHEN** `damaged-apng-with-an-empty-chunk-named-iend-before-its-last-frame.apng`,
  `apng-frames-of-two-chunks.apng` with an empty chunk named `IEND`, whose CRC is four zero
  bytes, before the `fcTL` chunk of its last frame, is decoded
- **THEN** decoding ends with a damage error that names the missing `IEND` chunk, after the 2
  frames FFmpeg reads

#### Scenario: A complete GIF or APNG file

- **WHEN** a complete GIF file, or a complete APNG file that FFmpeg opens as an animation, is
  decoded
- **THEN** no damage error names a missing trailer or `IEND` chunk

#### Scenario: Bytes after the mark

- **WHEN** the blocks of a GIF reach its trailer, or the chunks of an APNG file reach its `IEND`
  chunk, and more bytes follow
- **THEN** the file counts as reaching its end, and the times of its frames follow the other
  requirements, such as the one for a GIF image without a graphic control extension
