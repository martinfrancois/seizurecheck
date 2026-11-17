# Design

## Approach

- `stated_length::statement` runs once FFmpeg has opened the file and before the first packet.
  It reads the container's header with plain file reads and gives a `Statement`: unchecked,
  unstated, whole, short, or a count the packets must reach.
- FLV, ASF, Ogg and the `OpenDML` super index of AVI are settled when the file opens. AVI and
  IVF counts need the packets: `Reached` takes the times of each packet of the video stream.
  `feed` checks the statement at the end of the file, before it tells the decoder that the
  stream has ended, so a file that falls short is refused after the last frame it has.
- An AVI file whose index FFmpeg found is whole: the index is written after the last chunk, and
  ADR 0080 already refuses an index that places a chunk beyond the end of the file. Chunks
  without data after the last frame count towards `dwLength` and give no packet, so the frames
  of such a file need not reach it.
- FFmpeg's FLV reader keeps `filesize` only with `flv_full_metadata`, which `open_input` sets.
- NUT needs no code: FFmpeg's reader logs an error where the index at the end is missing.

## Why an error and not a note

The file shows that it was cut, and ADR 0080 refuses every other cut file. ADR 0222 has the
trial and the other options.
