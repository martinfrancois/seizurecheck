## ADDED Requirements

### Requirement: AVI chunks that contradict the file are damage

Where the list `movi` of an AVI file, read as FFmpeg reads stored chunks, holds a chunk named for
no stream, a `JUNK` chunk holding a whole chunk of a stream, or a chunk the file ends inside or
that reaches past the stated end of `movi`, or where `movi` states more bytes than the file has
beyond a missing pad byte, the decoder SHALL end with a damage error naming the chunk or list and
its byte. Why:
`docs/adr/0319-lengths-and-names-that-contradict-the-file-are-refused.md`.

#### Scenario: An AVI chunk named for no stream

- **WHEN** `damaged-chunk-named-for-no-stream.avi`, whose second chunk is named `0Xdc`, is
  decoded
- **THEN** decoding ends after 2 frames with a damage error that says the AVI chunk at byte 1576
  is named "0Xdc", which names no stream of the file

#### Scenario: A JUNK chunk that holds a picture

- **WHEN** `damaged-junk-chunk-holding-a-picture.avi` is decoded
- **THEN** decoding ends after 2 frames with a damage error that says the JUNK chunk at byte 1576
  holds a chunk of stream 0 at byte 1584

#### Scenario: A JUNK chunk that holds a change of palette

- **WHEN** `damaged-junk-chunk-holding-a-palette-change.avi` is decoded
- **THEN** decoding ends after 2 frames with a damage error that says the JUNK chunk at byte 1576
  holds a chunk of stream 0 at byte 1584

#### Scenario: An AVI file that ends inside a chunk

- **WHEN** `damaged-cut-inside-a-packet.avi`, `damaged-cut-inside-a-chunk-header.avi` or
  `damaged-junk-chunk-reaching-past-the-end.avi` is decoded
- **THEN** decoding ends with a damage error that says the file ends inside the chunk or its
  header at its byte

#### Scenario: A list movi that states more than the file or its chunks have

- **WHEN** `damaged-list-movi-reaching-past-the-end.avi` or
  `damaged-chunk-reaching-past-the-list-movi.avi` is decoded
- **THEN** decoding ends with a damage error that says the file ends inside the list movi at byte
  1236, or that the AVI chunk at byte 1880 reaches past the end of the list at byte 1236

#### Scenario: A corrupt packet of a chunk the file ends inside

- **WHEN** `damaged-chunk-named-for-no-stream-and-cut-inside-a-packet.avi` is decoded
- **THEN** decoding ends at the packet FFmpeg marks as corrupt with a damage error that says the
  file ends inside the AVI chunk at byte 1880

#### Scenario: Where the walk stops

- **WHEN** a list FFmpeg does not read into, a change of palette FFmpeg does not read whole, or a
  `RIFF` part `AVIX` comes before a contradiction, or a `JUNK` chunk longer than 99,999,992 bytes
  holds one
- **THEN** that contradiction gets no damage error from this check, and the walk goes on after
  the long `JUNK` chunk

#### Scenario: A JUNK chunk as long as VLC reads

- **WHEN** a `JUNK` chunk of 99,999,992 bytes holds a whole chunk of the video
- **THEN** decoding ends with a damage error that names the `JUNK` chunk and the chunk inside it

#### Scenario: An AVI file written to a pipe

- **WHEN** `unstated-length-written-to-a-pipe.avi` is decoded
- **THEN** it yields its 3 frames and no error

### Requirement: AVI lists inside movi that contradict the file are damage

Where a list or a part `AVIX` inside the list `movi` of an AVI file states fewer bytes than its
type, lies inside 16 other lists, or ends before a chunk inside it ends, the decoder SHALL end with
a damage error naming the list or the chunk and its byte. Why:
`docs/adr/0319-lengths-and-names-that-contradict-the-file-are-refused.md`.

#### Scenario: A list inside movi shorter than its type or than its chunks

- **WHEN** `damaged-list-shorter-than-its-type.avi`, with a list of 2 bytes,
  `damaged-avix-part-shorter-than-its-type.avi`, with a part `AVIX` of 3 bytes, or
  `damaged-chunk-reaching-past-its-list-rec.avi` is decoded, or a list inside `movi` states 3
  bytes
- **THEN** decoding ends with a damage error that names the list or the chunk and its byte

#### Scenario: An empty list inside movi

- **WHEN** a list inside `movi` states 4 bytes, only its type, and a chunk named for no stream
  follows it
- **THEN** the damage error names the chunk after the list, not the list

#### Scenario: Lists 16 deep

- **WHEN** a chunk of the video lies inside 16 lists `rec ` inside one another, and a chunk named
  for no stream follows them
- **THEN** the damage error names the chunk after the lists, not a list

#### Scenario: A list inside 16 others

- **WHEN** `damaged-list-inside-16-others.avi`, whose third chunk lies inside 17 lists `rec `, is
  decoded, or a list `INFO` lies inside 16 lists `rec `
- **THEN** decoding ends with a damage error that says the AVI list at its byte lies inside 16
  lists inside the list movi

### Requirement: MXF items that contradict the file are damage

The decoder SHALL end with a damage error that names the item and its byte where an MXF file,
read item by item from the furthest packet FFmpeg read, ends inside an item, its key or its
length, or where an item gives its length in more than 8 bytes or as the byte 0x80 alone. Why:
`docs/adr/0319-lengths-and-names-that-contradict-the-file-are-refused.md`.

#### Scenario: An MXF file cut inside an item or a fill item past the end

- **WHEN** `damaged-cut-inside-a-packet.mxf`, `damaged-cut-inside-a-key.mxf` or
  `damaged-fill-item-reaching-past-the-end.mxf` is decoded
- **THEN** decoding ends with a damage error that says the file ends inside the item or its
  header at its byte

#### Scenario: A length in 8 bytes, and bytes that start no key

- **WHEN** an item gives its length in 8 bytes, or the walk comes to bytes that start no key
- **THEN** the walk reads the length and goes on to the next item, or ends there without a
  finding, as FFmpeg looks for the next key

#### Scenario: A length FFmpeg does not read or reads as 0

- **WHEN** `damaged-fill-item-with-the-length-byte-89.mxf` or
  `damaged-fill-item-with-the-length-byte-80.mxf` is decoded
- **THEN** decoding ends with a damage error that says the MXF item at byte 8435 gives its length
  in 9 bytes, or gives no length, only the byte 0x80

#### Scenario: An MXF file written to a pipe

- **WHEN** `mpeg2-written-to-a-pipe.mxf` is decoded
- **THEN** it yields its 3 frames and no error

### Requirement: A feature the decoder does not implement is damage

Where a decoder for the video logs that it does not implement a feature, with the line of
`missing_feature_sample` in `libavutil/log.c`, the decoder SHALL end with a damage error that
names the decoder and the feature. Why:
`docs/adr/0319-lengths-and-names-that-contradict-the-file-are-refused.md`.

#### Scenario: H.264 data partitioning

- **WHEN** `damaged-missing-frame-after-a-data-partition.mp4` is decoded
- **THEN** decoding ends after 4 frames with the damage error
  `h264: data partitioning is not implemented`

### Requirement: A GIF that does not start with its signature is refused

Where the first `GIF87a` or `GIF89a` in a file FFmpeg reads as GIF does not start at byte 0, the
decoder SHALL end with a damage error that gives the byte where it starts and says that Chromium
does not show such a file. Why:
`docs/adr/0320-a-gif-that-does-not-start-with-its-signature-is-refused.md`.

#### Scenario: A GIF behind an ID3 tag

- **WHEN** `damaged-gif-behind-an-id3-tag.gif`, `gif-transparent.gif` behind an empty ID3v2.4
  tag of 10 bytes, is decoded
- **THEN** decoding ends after its 3 frames with a damage error that says the GIF signature is at
  byte 10, not at the start of the file

## REMOVED Requirements

### Requirement: A GIF behind other bytes is checked for its trailer from its signature

**Reason**: A GIF that does not start with its signature is refused before its trailer matters.

**Migration**: None; see "A GIF that does not start with its signature is refused".
