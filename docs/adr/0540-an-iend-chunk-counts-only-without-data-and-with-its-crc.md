---
status: accepted
date: 2026-12-01
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois]
---

# An IEND chunk counts as the end only without data and with its CRC

## Context and Problem Statement

[ADR 0304](0304-a-gif-without-its-trailer-and-an-animated-png-without-its-iend-chunk-are-refused-as-cut.md)
refuses an animated PNG whose chunks run to the end of the file without the `IEND` chunk. The
first version of that check took a file as whole as soon as it read the type of the chunk. FFmpeg
9.0.2 stops at the type too and logs nothing, so three kinds of damaged file got a verdict:

* a file cut inside the CRC of its `IEND` chunk;
* a file in which damage turned the type of a data chunk into `IEND`, so FFmpeg stops before that
  chunk's data;
* a file with an empty chunk named `IEND` and the CRC of another type before its last frame, so
  FFmpeg stops before that frame.

Which `IEND` chunk marks the end of the file? The decision was made with
[commit 42b1f03](https://github.com/martinfrancois/seizurecheck/commit/42b1f0322db816ce0bae00da83bc575cb21f8e13)
on 2026-12-01 and written into ADR 0304, which it narrows.
[Issue 545](https://github.com/martinfrancois/seizurecheck/issues/545) asked for a record of its
own.

## Decision Drivers

* A file that lost frames or bytes must not get a verdict as a complete one.
* No complete file may be refused, whichever writer made it.
* The check stays a few lines that read what FFmpeg stops at.

## Considered Options

* Count the chunk when it states no data and holds its CRC
* Count the chunk when it states no data
* Count any chunk named `IEND`
* Check the CRC of every chunk

## Decision Outcome

Chosen option: "Count the chunk when it states no data and holds its CRC", because it is the only
option that refuses all three kinds of file and reads no more than 12 bytes for it.

The PNG specification (Third Edition, W3C Recommendation of 24 June 2025) says in section 11.2.4
that the data of the `IEND` chunk is empty, and in section 5.3 that a chunk has a CRC also when it
has no data. The CRC covers the type and the data, so it is the same in every file: `AE 42 60 82`.
A chunk named `IEND` with a length above 0, with another CRC, or cut before the end of its CRC
does not end the file. seizurecheck then refuses the file as it refuses one without the chunk, with
the same message.

### Consequences

* Good, because each of the three kinds of damaged file now ends in an error.
* Bad, because this refuses files that ADR 0304 accepted. A writer that leaves out the last CRC or
  writes another would have its files refused, although a viewer shows every frame. No such file
  was found.
* Neutral, because the CRC of other chunks stays unchecked here.

### Confirmation

`the_chunks_of_a_png_end_at_its_iend_chunk_or_where_the_file_ends` in
`crates/seizurecheck-decode/src/apng.rs` cuts inside the CRC, states data and gives another CRC.
`a_gif_or_animated_png_without_the_mark_that_ends_it_is_damaged` in
`crates/seizurecheck-decode/tests/decode/stated_length.rs` decodes a file of each kind. Run
`cargo test --locked -p seizurecheck-decode`.

## Pros and Cons of the Options

### Count the chunk when it states no data and holds its CRC

The length must be 0 and the four bytes after the type must be `AE 42 60 82`.

* Good, because damage to the length, the type or the CRC shows.
* Bad, because it relies on every writer to write the CRC.

### Count the chunk when it states no data

The length must be 0. The CRC is not read.

* Good, because it needs no trust in a writer's CRC.
* Bad, because a file cut inside the CRC, and an empty chunk whose type was damaged into `IEND`,
  still count as whole.

### Count any chunk named `IEND`

The type alone ends the file, as FFmpeg reads it.

* Good, because the check and FFmpeg stop at the same place.
* Bad, because all three kinds of damaged file get a verdict.

### Check the CRC of every chunk

Every chunk of the file is read and its CRC computed.

* Good, because damage in any chunk would show.
* Bad, because it reads the whole file once more, and FFmpeg's decoder already fails on most
  damage in the data of a picture.

## More Information

On 2026-12-23 a scan of the PNG files on a development machine, outside this repository and
deduplicated by content, found 879 still PNG files and no animated one. All 879 end with an `IEND`
chunk without data and with this CRC. FFmpeg's APNG writer writes the CRC of every chunk
(`apng_write_chunk` in `libavformat/apngenc.c` of FFmpeg 9.0.3). Look at this again if a writer
turns up whose `IEND` chunk has no CRC or another one.
