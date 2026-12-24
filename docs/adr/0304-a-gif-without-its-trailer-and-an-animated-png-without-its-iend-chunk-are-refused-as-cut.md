---
status: accepted
date: 2026-11-30
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois]
---

# A GIF without its trailer and an animated PNG without its IEND chunk are refused as cut

Narrowed by [ADR 0312](0312-a-gif-behind-other-bytes-is-checked-for-its-trailer-from-its-signature.md): the blocks of a GIF are read from its first signature, where FFmpeg reads the frames, also after an ID3 tag or other bytes.

Narrowed by [ADR 0540](0540-an-iend-chunk-counts-only-without-data-and-with-its-crc.md): an `IEND` chunk counts as the mark only when it states no data and holds the CRC of an `IEND` chunk.

## Context and Problem Statement

A file cut at a frame boundary decodes without an error
([issue 13](https://github.com/martinfrancois/seizurecheck/issues/13)). ADR 0222 refuses such a file
where its container states its length or marks the end of the video, and ADR 0217 gives a note to
a format that states no length. A GIF and an animated PNG got neither: the limits page said that
such a file cut before its trailer or its `IEND` chunk gets a verdict on the frames up to the cut
and no note.

Both formats end with a mark. A GIF ends with the trailer, the byte 0x3B, which the GIF89a
specification (Version 89a, 31 July 1990, section 27) requires after the last block. A PNG ends
with its `IEND` chunk, which the PNG specification (Third Edition, W3C Recommendation of 24 June
2025, sections 5.6 and 11.2.4) requires as the last chunk; an animated PNG is a PNG, and its
`acTL` chunk is defined in section 11.3.6.1 of that edition. FFmpeg 9.0.2 reads both formats
without the mark: its GIF demuxer hands on raw bytes until the file ends
(`gif_read_packet` in `libavformat/gifdec.c`), and its APNG demuxer ends a frame at the next
`fcTL` chunk, at `IEND`, or where the file ends (`apng_read_packet` in
`libavformat/apngdec.c`), and nothing logs a missing mark.

Measured with seizurecheck at `main` e5e5ab2e on the GIF (40 frames) and the animated PNG (20 frames)
of the real-footage set, and on an animated PNG of 6 frames of 640 by 360 from FFmpeg 8.1.3,
whose frames span 7 data chunks each (the evidence is kept outside the repository; the fixtures
reproduce each case):

| Cut | Result |
| --- | --- |
| GIF without its trailer, or without its last block terminator and trailer | verdict, no note |
| GIF cut before the graphic control extension of its last image | verdict on 39 frames, no note |
| GIF cut inside the last image, at or between data sub-blocks, inside its descriptor or inside its extension | refused: FFmpeg's decoder fails |
| Animated PNG without `IEND` | verdict, no note |
| Animated PNG cut before the `fcTL` chunk of its last frame | verdict on the frames before it, no note |
| Animated PNG cut between two data chunks of its last frame | verdict with a part of the last frame, no note |
| Animated PNG cut inside a chunk of its last frame | refused: FFmpeg marks the packet as corrupt |

The limits page said that an animated PNG cut inside a frame gets no verdict. That holds only for
a cut inside a chunk.

How should seizurecheck treat a GIF or an animated PNG that lacks its end mark? The answer narrows
[ADR 0217](0217-a-cut-at-a-frame-boundary-of-a-stream-that-states-no-length-is-named.md) and
[ADR 0222](0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md).

## Decision Drivers

* A cut file must end in an error, as a cut inside a frame does
  ([ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md)).
* No complete file may be refused, whichever writer made it.
* One mechanism for every container that marks its end
  ([ADR 0222](0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md)).

## Considered Options

* Refuse a file whose blocks or chunks run to its end without the mark
* Give such a file the note of ADR 0217
* Compare the frame count of the `acTL` chunk with the frames read
* Keep it as it is

## Decision Outcome

Chosen option: "Refuse a file whose blocks or chunks run to its end without the mark", because the
mark is required by both formats and written by every writer found, also to a pipe, so its absence
shows a cut, and it is the only option that also catches a cut between two data chunks of a frame.

seizurecheck reads the blocks of a GIF, and the chunks of an animated PNG, from the start of the file.
Where they reach the trailer or `IEND`, the file is whole, and bytes after the mark are left to
FFmpeg's reading, as before: they do not make the file count as cut, and a GIF with bytes after
its trailer keeps FFmpeg's time for an image without a graphic control extension
([ADR 0227](0227-a-gif-frame-without-a-graphic-control-extension-lasts-100-ms.md)). Where they
run to the end of the file without it, seizurecheck refuses the file as damaged once FFmpeg has
read every frame, as ADR 0222 does for an Ogg stream without its end-of-stream flag. A GIF whose
blocks stop at a byte that starts no block is left to FFmpeg's reading too. The message names the
missing mark: "the GIF ends without the trailer that ends every GIF", "the animated PNG ends
without the IEND chunk that ends every PNG".

### Consequences

* Good, because a GIF or an animated PNG cut at a frame boundary, and an animated PNG cut between
  the data chunks of a frame, now ends in an error and gets no verdict.
* Good, because no writer has to be trusted for a count: the mark is a fixed byte or chunk.
* Bad, because a file that a writer stopped before its last byte or chunk, with every frame
  complete, is refused too, where a browser shows every frame. No such file was found.
* Neutral, because a file cut inside a chunk of a frame, or inside a GIF image, was refused
  before wherever FFmpeg's decoder failed on it, and is now refused in every case. A cut between
  two data chunks of a frame was not refused before, and is now.

### Confirmation

`a_gif_or_animated_png_without_the_mark_that_ends_it_is_damaged`,
`a_gif_or_animated_png_cut_inside_a_frame_is_damaged_in_ffmpegs_reading` and
`a_complete_file_of_a_container_that_states_its_length_reads_to_its_end_without_a_note` in
`crates/seizurecheck-decode/tests/decode/stated_length.rs`, on the fixtures that `generate.sh` cuts
from `gif-transparent.gif`, `apng-delays-of-a-thirtieth.apng` and `apng-frames-of-two-chunks.apng`:
without the mark, before the last frame, between the two data chunks of the last frame, inside
the last frame, inside the CRC of the `IEND` chunk, where FFmpeg stops at the chunk's type and
reads every frame, with the type of the last data chunk changed to `IEND`, where FFmpeg stops
before that chunk's data, and with an empty chunk named `IEND` and a CRC of zeros before the last
frame, where FFmpeg stops before that frame.
`an_animated_image_that_is_cut_short_between_two_frames_gets_no_verdict` in
`crates/seizurecheck-cli/tests/cli.rs` runs the command on two of them. The unit tests
`the_blocks_of_a_gif_end_at_its_trailer_or_where_the_file_ends` in `plays.rs` and
`the_chunks_of_a_png_end_at_its_iend_chunk_or_where_the_file_ends` in `apng.rs` cover bytes after
the mark, a byte that starts no block, an `IEND` chunk that states data, which is refused, and
cuts inside a block or chunk, the `IEND` chunk included. Run
`cargo test --locked -p seizurecheck-decode`.

## Pros and Cons of the Options

### Refuse a file whose blocks or chunks run to its end without the mark

seizurecheck holds the end of the blocks or chunks against the mark and refuses the file when the mark
is missing.

* Good, because it catches every cut that leaves whole blocks or chunks, at a frame boundary or
  not.
* Good, because it uses the statement and the refusal of ADR 0222.
* Bad, because it reads the blocks or chunks of the file once more, besides the reading at open
  that finds the delays.

### Give such a file the note of ADR 0217

The report would say that a cut at a frame boundary looks complete, as for an elementary stream.

* Good, because no file would lose its verdict.
* Bad, because the note is for formats that state no end, and these two do. A verdict on a file
  whose end is gone could miss the flashes in the frames that are gone.

### Compare the frame count of the `acTL` chunk with the frames read

An animated PNG states its number of frames in its `acTL` chunk.

* Good, because the count is a statement like the frame count of an IVF file.
* Bad, because FFmpeg's APNG writer writes 0xFFFFFFFF there when it writes to a pipe
  (`flush_packet` in `libavformat/apngenc.c` writes it, and `apng_write_trailer` fills in the
  count only when it can seek), so such files would need the note anyway, and a cut between two
  data chunks of the last frame keeps the count of frames.
* Bad, because a GIF states no count.

### Keep it as it is

A GIF or APNG file cut at a frame boundary keeps getting a verdict on the frames up to the cut.

* Good, because nothing changes.
* Bad, because a cut file gets a verdict on part of the animation.

## More Information

Writers. FFmpeg 9.0.2's GIF writer adds the trailer in `gif_write_trailer` unless the last packet
ends with it, and its APNG writer writes `IEND` in `apng_write_trailer`, whether or not it can
seek. A survey read the GIF and PNG files on a development machine outside this project: npm
packages, Gradle, Go and Python distributions and other projects, deduplicated by content.

| Files | Mark at the end | Bytes after the mark | Mark missing |
| --- | --- | --- | --- |
| 133 GIF | 117 | 15 | 1, cut inside its image data (`earth.gif` of the Tk 8.6 demos) |
| 5 animated PNG | 5 | 0 | 0 |
| 10,279 still PNG | 10,276 | 1 | 2, both test files of the Go standard library that are invalid on purpose |

Apart from the Go test file without `IEND`, no file had complete blocks or chunks and no mark.
The animated PNG files are few, so for them the decision rests mainly on the PNG specification
and on FFmpeg's writer. The real-footage GIF and animated PNG both end with their mark.

Browsers show the frames of a GIF or an animated PNG up to where the file ends, so a viewer sees
the frames seizurecheck refuses to analyse, minus those that are gone. Look at this again if a writer
turns up that leaves out the mark.

A complete animated PNG whose chunks before its first frame do not fit the first 2,048 bytes that
FFmpeg probes is opened with FFmpeg's APNG reader as well, so this record applies to it
([ADR 0313](0313-an-animated-png-longer-than-ffmpeg-s-probe-before-its-first-frame-is-read-as-an-animation.md)).
