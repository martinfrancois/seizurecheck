---
status: accepted
date: 2026-12-31
decision-makers: ["implementing coding agent, under martinfrancois's instruction to check the memory before the first picture is decoded"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A picture too large for the memory is refused before FFmpeg decodes it

## Context and Problem Statement

[ADR 0337](0337-the-command-refuses-an-analysis-that-needs-more-memory-than-is-available.md) compares the
memory an analysis needs with the memory there is. The comparison needs the picture size, and the command
took that from the first decoded picture. FFmpeg also decodes the first pictures of many codecs on its own,
while `avformat_find_stream_info` reads ahead to learn about the streams. So the decoder held a few pictures
of the stated size before the comparison ran. A GIF of 20000 by 10000 pixels took 1,917 MiB under
`--memory 1GB` before the message that 1 GB is not enough. Where the machine had less, the system ended the
program with no message.

How does the command compare the memory before a decoder takes memory for a picture?

## Decision Drivers

* Too little memory must end the run with exit code 3 and the message that says what to do, also on a small
  machine.
* The memory there is must never change a result. At every value a file gets the result it would get without
  this check, or exit code 3.
* A size can stand in the container, in the bitstream or in both. The check must hold for the size the decoder
  is about to use.

## Considered Options

* A reading of its own that sizes the first pictures with limited decoders, before FFmpeg reads ahead
* FFmpeg's `max_pixels` in the reading ahead itself
* The size the container states, compared before FFmpeg reads ahead
* Limit each allocation of FFmpeg with `av_max_alloc`
* A fixed limit on the picture size
* Analyse in a child process and report when the system ends it

## Decision Outcome

Chosen option: "A reading of its own that sizes the first pictures with limited decoders, before FFmpeg reads
ahead", because the limited decoders can only end the run. What FFmpeg learns when it reads ahead comes from
decoders without a limit, as before, so it does not depend on the memory.

What FFmpeg learns there decides a lot: which stream is the video (`av_find_best_stream` ranks by the packets
seen and the bit rate after the disposition), the frame rate, the first time, the field order, the pixel format
and how many pictures can come out of order.

The reading opens the file a second time and gives each video stream a decoder until that has taken a packet and
knows the size of the pictures, or up to the 5,000,000 bytes that FFmpeg reads ahead at most. It drops each decoder
at once, so a file with many streams takes no more memory than in FFmpeg's own reading. Each decoder has FFmpeg's option `max_pixels`, which it compares
with a stated size before it allocates the picture. The limits are:

* For a stream that can be the video, twice the pixels whose first estimate fits, and at least 4096 by 2048.
  Twice, because a decoder counts the picture as it is stored: up to whole blocks, with rows of a multiple of 64
  pixels, and before the stream's own crop. At least 4096 by 2048, because the fixed part of the estimate covers
  such a picture. The comparison of ADR 0337 still runs on the first picture and decides in between.
* For any other video stream, four times that: a picture attached to the file, such as cover art, and a stream
  whose disposition ranks below another's. Its pictures are decoded and not analysed, which needs about 12 bytes
  per pixel where the analysis needs 100 to 1,115.

Where the shape of the pictures changes, the command analyses the rule sets in two parts one after the other. The
larger of the two parts' limits counts.

After FFmpeg read ahead, the size it found for the video is compared with the limit once more. That covers a
decoder that does not name the size, such as the one for Dirac and VC-2, and its file gets the same refusal.

The decoder that reads the video for the analysis has the limit only for H.264, HEVC, VVC, VP8, VP9, AV1 and
MPEG-2. Their size can change partway, and their decoders name the size in every error that the limit causes, so
the refusal is never mistaken for damage. Other decoders have none, as before: FFmpeg's decoder for JPEG 2000 also
compares the number of precincts and says "Cannot allocate memory", and Motion JPEG with two fields in a packet
could lose one of them.

A time range can end before the first picture that is too large, while the decoder has met that picture already and
dropped the last ones before it. The report would then lack what those say about the file. So the run also ends with
exit code 3 when the frame after the last one the analysis asked for is that refusal. Readings of the file after the
analysis, for the still frames and marks of the report for example, have no limit.

### Consequences

* Good, because the refusal costs about 10 MiB for most files in the table below instead of memory for whole
  pictures.
* Good, because a missed or misread message of a limited decoder leaves the file to the check that was there
  before.
* Bad, because some files that got a verdict with little memory now end with exit code 3:
  * A file with several video streams that can be the video, when one of them is too large, also when FFmpeg
    would pick another. That stays unknown until FFmpeg read ahead without a limit.
  * A file with cover art or another video stream beside the video that is above its own limit, so above 33
    million pixels at least.
  * A file whose container states a far larger size than its pictures have, or whose stream crops away more than
    half of each picture.
  * A video in H.264, HEVC, VVC, VP8, VP9, AV1 or MPEG-2 whose pictures grow partway, with a time range that ends
    shortly before. The decoder reads the larger picture before it gives the last ones of the range, or as the frame
    after them.
  More memory gives each of them the verdict.
* Bad, because a file that is short of memory and that seizurecheck refuses for its content can end with exit
  code 3 instead of 2, since the memory is compared first.
* Bad, because the message counts the picture as it is coded. The shape of its pixels is not known before the
  first picture, so for pixels that are not square it can name a smaller size and less memory than the analysis
  needs. A second run with that much memory then names the rest.
* Bad, because these pictures still take memory before they are refused: one between one and two times what fits,
  Dirac and VC-2, a stream that the container names only after its start, and one that grows within the bytes that
  FFmpeg reads ahead or grows later in a codec without the limit.
* Bad, because the container is opened twice, and the first packets of each video stream are decoded once more.

### Confirmation

`a_limit_ends_the_reading_or_changes_nothing` in `crates/seizurecheck-decode/tests/decode/most_pixels.rs` reads every
media fixture with ten limits from a sixteenth of its pixels to 4096 by 2048. Each must refuse a picture or give the
same facts, frames and error as no limit. The tests beside it cover every codec, two video streams, cover art and
VC-2. `crates/seizurecheck-cli/tests/first_picture_memory.rs` compares the peak memory of the command with that of
`--help`, on Linux and macOS. `a_range_that_ends_before_a_picture_too_large_for_the_memory_keeps_its_report` in
`crates/seizurecheck-cli/tests/cli.rs` checks the ranges that end near such a picture.

Before a codec gets the limit for the whole reading, that sweep must pass with it.

## Pros and Cons of the Options

### A reading of its own that sizes the first pictures with limited decoders, before FFmpeg reads ahead

`too_large_ahead` in `crates/seizurecheck-decode/src/ffi/mod.rs` opens the container, gives each video stream a
decoder with `max_pixels` and returns a size or nothing.

* Good, because nothing it learns reaches a run that goes on.
* Good, because the decoder itself compares the size it is about to use, wherever that comes from.
* Bad, because of the second opening.

### FFmpeg's `max_pixels` in the reading ahead itself

`avformat_find_stream_info` takes options for the decoder of each stream.

* Good, because the file is opened once.
* Bad, because a decoder that hits the limit leaves FFmpeg without the facts of its stream. In a file with a large
  flashing stream and a small calm one, FFmpeg then picked the small one, which passes.
* Bad, because FFmpeg takes no options for the streams of FLV and MPEG program streams, which come later.

### The size the container states, compared before FFmpeg reads ahead

MP4, Matroska, GIF and others state a size in their header.

* Good, because it needs no decoder.
* Bad, because MPEG transport streams and bare bitstreams state none, and the bitstream can state another size
  than the container.

### Limit each allocation of FFmpeg with `av_max_alloc`

FFmpeg refuses a single allocation above a set number of bytes.

* Good, because it is one call for all codecs.
* Bad, because the value holds for the whole process, so two files opened at once share it.
* Bad, because dav1d allocates on its own, and a refused allocation looks like any other lack of memory.

### A fixed limit on the picture size

Every picture above a set number of pixels is refused, as ADR 0337 considered.

* Good, because it is one line.
* Bad, because a value that admits 16K video lets a decoder take more than a small machine has.

### Analyse in a child process and report when the system ends it

The command starts itself again and says that memory ran short when the child is killed.

* Good, because it covers every reason to run out of memory.
* Bad, because the system can end the parent or another program instead.
* Bad, because the memory is taken first, which slows the whole machine.

## More Information

Peak resident memory of the release build under all six rule sets with `--memory 1GB`, before
(`main` at 91c355c58) and after, on Linux with FFmpeg 9.0.3, 2026-12-31. Each file is too large for 1 GB and
ends with exit code 3 and the message about too little memory in both. The GIF has 20000 by 10000 pixels, the AV1 file
8192 by 4352 with pixels that are not square, and the others 8192 by 8192, the last one from its second part on:

| File | Before | After |
| --- | ---: | ---: |
| GIF | 1,917 MiB | 9 MiB |
| APNG | 585 MiB | 8 MiB |
| WebP | 649 MiB | 9 MiB |
| H.264 in MP4 | 740 MiB | 9 MiB |
| HEVC in MP4 | 793 MiB | 9 MiB |
| AV1 in MP4 | 644 MiB | 9 MiB |
| ProRes in MOV | 780 MiB | 9 MiB |
| VP9 in WebM | 544 MiB | 9 MiB |
| H.264 in FLV | 741 MiB | 34 MiB |
| Raw video in NUT | 269 MiB | 17 MiB |
| H.264 that starts with 640 by 640 pixels | 684 MiB | 95 MiB |

Each file was also run by both builds at each of a row of `--memory` values, and exit code, standard output, JSON
report and standard error were compared, against `main` at 1ea37185d. The runs with a time range also compared the
HTML report. Every run gave the result of `main` at that value or exit code 3:

| Files | Values of `--memory` | Runs | As `main` | Exit code 3 | of those, a verdict on `main` |
| --- | --- | ---: | ---: | ---: | ---: |
| all 1,053 media fixtures, 1 and 4 threads, a build without the least of 4096 by 2048 | 24, 160 MB to 3 GB | 50,544 | 40,854 | 9,690 | 66 |
| the same files and build with `--to 0.1`, and with `--from 0.04 --to 0.2` | 6, 161 MB to 3 GB | 12,636 | 9,790 | 2,846 | 24 |
| 28 generated files with two video streams, cover art, VC-2, JPEG 2000 or growing pictures | 14, 200 MB to 3 GB | 392 | 206 | 186 | 18 |
| 10 of those whose pictures grow at 2 s, 1 and 4 threads, 9 time ranges that end from 1.76 s to 2.2 s | 4, 300 MB to 3 GB | 720 | 468 | 252 | 144 |

The 66 are 11 files of 64 by 32 pixels in MPEG-4, WMV 8 and Sorenson H.263, for which FFmpeg also compares a buffer
of 280 rows with the limit. With the least of 4096 by 2048 only a picture wider than 29,000 pixels can meet that.

A file with thirty H.264 streams of 3840 by 2160 pixels takes 619 MB with `--memory 500MB`, as on `main`.

Opening an MP4 file of two hours with 432,000 pictures takes 24 ms more.

Look at this again when FFmpeg gives the refusal an error code of its own.
