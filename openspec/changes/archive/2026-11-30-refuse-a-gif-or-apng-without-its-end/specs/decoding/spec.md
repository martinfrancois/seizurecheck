## ADDED Requirements

### Requirement: A GIF or APNG file without the mark that ends it

The decoder SHALL end with a damage error where the blocks of a GIF file run to the end of the
file without its trailer, or the chunks of an APNG file run to the end of the file without its
`IEND` chunk. Bytes after the mark SHALL NOT make the file count as cut. Why:
`docs/adr/0304-a-gif-without-its-trailer-and-an-animated-png-without-its-iend-chunk-are-refused-as-cut.md`.

#### Scenario: A GIF without its trailer

- **WHEN** a GIF of 3 frames is cut before its trailer, or before the graphic control extension
  of its last image
- **THEN** decoding ends with a damage error that names the missing trailer, after the frames
  before the cut

#### Scenario: An APNG file without its IEND chunk

- **WHEN** an APNG file is cut before its `IEND` chunk, before the `fcTL` chunk of its last frame,
  or between two data chunks of its last frame
- **THEN** decoding ends with a damage error that names the missing `IEND` chunk, after the frames
  FFmpeg reads

#### Scenario: A complete GIF or APNG file

- **WHEN** a complete GIF or APNG file is decoded
- **THEN** every frame is yielded and no error

#### Scenario: Bytes after the mark

- **WHEN** the blocks of a GIF reach its trailer, or the chunks of an APNG file reach its `IEND`
  chunk, and more bytes follow
- **THEN** the file counts as reaching its end
