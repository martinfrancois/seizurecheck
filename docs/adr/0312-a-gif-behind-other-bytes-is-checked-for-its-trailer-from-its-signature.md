---
status: superseded by [ADR 0320](0320-a-gif-that-does-not-start-with-its-signature-is-refused.md)
date: 2026-11-30
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois]
---

# A GIF behind other bytes is checked for its trailer from its signature

Superseded by [ADR 0320](0320-a-gif-that-does-not-start-with-its-signature-is-refused.md), which refuses a GIF that does not start with its signature before its trailer is checked.

## Context and Problem Statement

[ADR 0304](0304-a-gif-without-its-trailer-and-an-animated-png-without-its-iend-chunk-are-refused-as-cut.md)
refuses a GIF whose blocks run to the end of the file without the trailer, and reads the blocks
from the start of the file. A file that does not start with a GIF signature counted as no GIF, so
the check gave no answer for it
([issue 341](https://github.com/martinfrancois/seizurecheck/issues/341)).

FFmpeg 9.0.2 plays such a file. Its GIF reader has no ID3 handling of its own: it passes over
every byte before the first `GIF87a` or `GIF89a` in the file (`resync` in `libavformat/gifdec.c`)
and reads the frames from there. Which reader FFmpeg picks depends on the bytes before the
signature and on the file name. Its probe passes over ID3v2 tags by their stated length
(`av_probe_input_format3` in `libavformat/format.c`), so a GIF right after one or more tags is
read as GIF under any name. Other bytes, and a tag whose stated length runs past the end of the
file, leave the GIF reader only the score of the `.gif` extension.

Measured with seizurecheck's decoder and the pinned FFmpeg 9.0.2, on `damaged-gif-without-its-trailer.gif`
(3 frames) and the complete `gif-transparent.gif`, each behind the bytes in the first column, under
the names `.gif` and `.bin`:

| Bytes before the GIF | FFmpeg reads as GIF | Frames | A cut GIF before this change |
| --- | --- | --- | --- |
| none | both names | 3 | damage error after 3 frames |
| an empty ID3v2.4 tag of 10 bytes | both names | 3 | no error |
| two tags, a tag of 64 bytes, a tag with a footer, a tag whose stated length covers 3 more bytes | both names | 3 | no error |
| a tag, then 5 other bytes | `.gif` only | 3 | no error |
| 10 zero bytes, or `GGIF8xyz` | `.gif` only | 3 | no error |
| a tag whose stated length runs past the end of the file | `.gif` only; `.bin` goes to the MP3 reader, which seizurecheck does not open | 3 | no error |
| a tag whose stated length ends inside the GIF signature | `.gif` only | 3 | no error |
| a tag that holds `GIF89a` and zeros | neither: FFmpeg reads the first signature and refuses the file | 0 | refused at open |

In every row with bytes before the GIF where FFmpeg reads the file as GIF, it gives the same 3
frames as without them, and a cut GIF got a verdict on them.

The animated PNG, WebP and AVIF readers of FFmpeg 9.0.2 refuse the same files. Behind an empty
ID3v2.4 tag, 10 zero bytes, or a tag whose stated length runs past the end of the file,
`apng-rgba-8.apng`, `damaged-apng-without-its-end.apng`, `webp-rgba.webp`,
`webp-delays-of-0-ms.webp`, `still.webp`, `still.png` and `avif-delays-of-10-ms.avif` were each
refused at open or at the first frame, under their own extension and as `.bin`. The APNG reader
looks for the PNG signature at the start of the file (`apng_read_header` in
`libavformat/apngdec.c`). So only the GIF has the gap.

Where should the trailer check read the blocks of a GIF that FFmpeg reads after other bytes?

## Decision Drivers

* A cut GIF must not get a verdict because bytes stand in front of it.
* The check reads the bytes FFmpeg reads the frames from, so that what it calls complete is what
  FFmpeg decodes.
* A complete file that FFmpeg plays in full keeps its verdict.
* Chromium does not show such a file. Chromium 156 (Chrome for Testing 156.0.8078.4, headless)
  failed to load `gif-transparent.gif` behind each of the tags and bytes above and loaded it
  without them. Other browsers were not measured.

## Considered Options

* Read the blocks from the first GIF signature in the file
* Pass over ID3v2 tags by their stated length
* Refuse a GIF that does not start with its signature

## Decision Outcome

Chosen option: "Read the blocks from the first GIF signature in the file", because it reads the
same bytes as FFmpeg's GIF reader in every row of the table, a tag or not, and refuses a cut GIF
in each of them while a complete one keeps its verdict.

The search is the same as FFmpeg's: the first place where `GIF87a` or `GIF89a` stands. The trailer
check then reads the blocks from there as ADR 0304 describes. Bytes before the signature change
nothing else. The times of the frames, the play count and the count of delays of 0 stay as they
were for such a file: seizurecheck reads those only from a GIF that starts with its signature, so the
frames keep the times FFmpeg reads, with the short delays of
[ADR 0224](0224-a-looping-image-shows-a-short-frame-delay-for-100-ms-as-browsers-do.md), and no
play count is reported. Which viewer such a file should be timed for is martinfrancois's question in
[issue 347](https://github.com/martinfrancois/seizurecheck/issues/347); this record does not answer
it.

### Consequences

* Good, because a GIF behind an ID3 tag or other bytes that is cut before its trailer is refused
  as damaged, with the message of a GIF that starts with its signature.
* Good, because a complete GIF behind other bytes decodes as before, to the same frames.
* Neutral, because a file without any GIF signature still gives no answer, and FFmpeg does not open
  it as GIF.
* Bad, because the reading of the times and the play count still differs between a GIF that
  starts with its signature and one behind other bytes, until [issue 347](https://github.com/martinfrancois/seizurecheck/issues/347) is decided.

### Confirmation

`the_blocks_of_a_gif_behind_other_bytes_are_read_from_its_first_signature` in
`crates/seizurecheck-decode/src/plays.rs` covers a tag, bytes that start like a signature, and a
signature inside the bytes before. `a_gif_or_animated_png_without_the_mark_that_ends_it_is_damaged`
and `a_complete_file_of_a_container_that_states_its_length_reads_to_its_end_without_a_note` in
`crates/seizurecheck-decode/tests/decode/stated_length.rs` run the fixtures
`damaged-gif-without-its-trailer-behind-an-id3-tag.gif` and
`gif-transparent-behind-an-id3-tag.gif`, which `generate.sh` writes. Run
`cargo test --locked -p seizurecheck-decode`.

## Pros and Cons of the Options

### Read the blocks from the first GIF signature in the file

The trailer check reads the file up to the first `GIF87a` or `GIF89a` and reads the blocks from
there, whatever stands before it.

* Good, because it is what FFmpeg's GIF reader does, so the check follows the reader in every case
  in the table, also in those where only the `.gif` name brings the file to that reader.
* Good, because it is a few lines in `plays.rs` and needs no knowledge of ID3.
* Bad, because a file whose bytes before the GIF hold a signature, such as a tag with a GIF picture
  in it, is checked from that signature. FFmpeg reads the frames from there too, so the check still
  follows the frames FFmpeg decodes.

### Pass over ID3v2 tags by their stated length

The trailer check reads ID3v2 headers, as FFmpeg's probe does, and starts the blocks after them.

* Good, because it covers the tags that [issue 341](https://github.com/martinfrancois/seizurecheck/issues/341) names.
* Bad, because FFmpeg's GIF reader does not do it. Bytes other than a tag, a tag followed by other
  bytes and a tag whose stated length runs past the end of the file all reach that reader under a
  `.gif` name, and the check would miss a cut in each of them.

### Refuse a GIF that does not start with its signature

Any file that FFmpeg reads as GIF but that does not start with a GIF signature gets no verdict.

* Good, because Chromium does not show such a file, and the question of [issue 347](https://github.com/martinfrancois/seizurecheck/issues/347)
  would not arise.
* Bad, because a complete file that FFmpeg-based players show in full loses its verdict. That is a
  change of what gets a verdict, which [issue 347](https://github.com/martinfrancois/seizurecheck/issues/347) leaves to martinfrancois.

## More Information

This record narrows ADR 0304, which reads the blocks from the start of the file. The measurement
files were built from the decoder fixtures by a script outside the repository; the two fixtures
above reproduce the tag case. Look at this again when [issue 347](https://github.com/martinfrancois/seizurecheck/issues/347) is decided.
