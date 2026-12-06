## ADDED Requirements

### Requirement: The size the RIFF header gives an AVI file

The decoder SHALL refuse an AVI file, with or without an index, before the first frame where a
chunk it stores from `movi` on is longer than the size its header `RIFF` gives plus 8 bytes, or
where FFmpeg would search byte by byte at a point after which such a chunk still fits, unless
that size is 0. Settled in
`docs/adr/0223-an-avi-file-gets-a-verdict-only-where-ffmpeg-reads-its-chunks-alike-from-a-pipe.md`.

#### Scenario: A chunk a byte longer than the size the RIFF header gives plus 8 bytes

- **WHEN** an AVI file of raw video without an index is decoded whose header `RIFF` gives the
  length of a chunk of the video less 9 bytes, so FFmpeg searches each chunk from a pipe
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: Chunks as long as the size the RIFF header gives plus 8 bytes

- **WHEN** an AVI file of 9 frames of raw video without an index is decoded whose header `RIFF`
  gives the length of a chunk of the video less 8 bytes
- **THEN** the 9 frames are those of the source

#### Scenario: A chunk that holds the next one

- **WHEN** an AVI file of raw video without an index whose header `RIFF` gives the length of a
  chunk less 8 bytes is decoded whose fifth chunk has the length of two chunks and a header, so
  FFmpeg finds the sixth inside it from a pipe
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: A RIFF size of 0

- **WHEN** an AVI file of 9 frames of raw video without an index is decoded whose header `RIFF`
  gives a size of 0
- **THEN** the 9 frames are those of the source
