---
status: accepted
date: 2026-11-17
decision-makers: ["orchestrating and implementing coding agents, under the owner's autonomy rule of 2026-11-13; the owner has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A complete FLV file whose metadata FFmpeg cannot read gets a verdict

Narrowed by [ADR 0251](0251-flv-tags-must-fit-and-agree-with-their-backward-sizes.md): FLV tag bounds and backward sizes must agree even when the metadata size matches.

## Context and Problem Statement

seizurecheck refuses a file as damaged once FFmpeg logs an error
([ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md)). Three kinds of complete file
make FFmpeg 9.0.2 log one at the opening, although it then reads every frame:

* An FLV file that GStreamer's `flvmux` writes to a file it can seek in
  ([issue 218](https://github.com/martinfrancois/seizurecheck/issues/218)). `flvmux` puts
  `duration` and `filesize` into the `onMetaData` tag and pads it with a string named
  `gstfiller`, which leaves room for the keyframe index it writes at the end
  ([`gst_flv_mux_preallocate_index`](https://github.com/GStreamer/gstreamer/blob/1.28.3/subprojects/gst-plugins-good/gst/flv/gstflvmux.c#L1207-L1233)).
  At the end it writes the size of the file into `filesize`, the index after it, and the filler
  again in the room the index leaves: 18 bytes for each of the 128 entries the index has room for
  that it does not use, less 14
  ([`gst_flv_mux_rewrite_header`](https://github.com/GStreamer/gstreamer/blob/1.28.3/subprojects/gst-plugins-good/gst/flv/gstflvmux.c#L2689-L2709)).
  With fewer than 71 entries the string is 1,024 bytes or longer: 2,236 bytes for 3 frames.
  FFmpeg's reader reads a string value into a buffer of 1,024 bytes (`amf_parse_object` in
  `libavformat/flvdec.c`), fails on a longer one, logs "AMF_DATA_TYPE_STRING parsing failed" and
  stops reading the metadata. Issue 218 says 256 bytes, the buffer of `parse_keyframes_index`.
  The same pipeline with `streamable=true`, or writing to a pipe, adds no filler and states no
  size.
* An FLV file that FFmpeg's own writer writes to a pipe with `-flvflags add_keyframe_index`.
  The writer opens a `keyframes` object in the metadata and closes it, and leaves the rest,
  with the end of the metadata, to the trailer, which cannot seek back on a pipe
  (`flv_write_header` and `flv_write_trailer` in `libavformat/flvenc.c`). The metadata then
  has no end marker, and the reader logs "Keyframe index parsing failed" and "Missing
  AMF_END_OF_OBJECT in AMF_DATA_TYPE_MIXEDARRAY, found 0". Written to a pipe, it states no size
  of the file either.
* A NUT file written without its index, as `-write_index 0` does
  ([issue 219](https://github.com/martinfrancois/seizurecheck/issues/219)). The NUT format allows
  it. FFmpeg's reader logs "no index at the end" as a warning and "read_timestamp failed." as an
  error while it looks for the duration (`libavformat/nutdec.c`).

[ADR 0222](0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md)
refuses a file cut at a packet boundary where its container states a length that the file falls
short of. FFmpeg logs the same errors for a file of each kind cut short: the metadata of the
first two kinds sits at the start, and a NUT file cut short has lost its index, which is how ADR
0222 finds such a cut.

Which of these files can seizurecheck give a verdict without passing a file that was cut short?

## Decision Drivers

* A verdict must cover every frame of the file
  ([ADR 0222](0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md)).
* An error FFmpeg logs is set aside only where seizurecheck shows by other means that it costs no
  frame and that the file is whole.
* A complete file from a common writer should get a verdict.

## Considered Options

* Set the error aside where seizurecheck reads the metadata whole and it states the size of the file
* Set the errors of these writers aside whatever the file states
* Refuse all three, as before

## Decision Outcome

Chosen option: "Set the error aside where seizurecheck reads the metadata whole and it states the
size of the file", because only there does the file itself show that nothing of it is missing.

* seizurecheck reads the `onMetaData` tag of an FLV file itself, with AMF0, the format the tag is
  written in. Where the whole tag reads to its end marker, holds a string value of 1,024 bytes or
  more, and states a `filesize` that is the size of the file, and FFmpeg logged nothing at the
  opening but "AMF_DATA_TYPE_STRING parsing failed", the error does not end the decoding. The
  size is the number FFmpeg would print into the metadata, as ADR 0222 reads it.
* Every other error stays: a file cut short of its `filesize`, metadata that does not read whole,
  or another error with this one, is refused as damaged as before.
* An FLV file of FFmpeg's writer written to a pipe with a keyframe index stays refused as
  damaged. Its metadata does not end, as metadata cut by damage does not, and the file states no
  size that would show the rest whole.
* A NUT file without an index stays refused as damaged. Its bytes are those of a file cut at a
  packet boundary, and nothing else in a NUT file states its length.

### Consequences

* Good, because a file of `flvmux` written to a file, the default of its writer, gets a verdict
  on all its frames.
* Good, because a file cut short still gets refused: its `filesize` is larger than the file.
* Bad, because FFmpeg skips the metadata after the filler, such as `framerate`, `width` and
  `height`. FFmpeg takes these from the video stream itself: the report of the 50-frame file of
  issue 218 is that of the same video written with `streamable=true`, which has no filler, but
  for the note that the second states no length.
* Bad, because complete FLV files of FFmpeg's writer to a pipe with a keyframe index, and
  complete NUT files without an index, get no verdict. The refusal names FFmpeg's error, and the
  file must be written again, or remuxed, to be checked.
* Neutral, because seizurecheck reads up to the first megabyte of an FLV file once more where FFmpeg
  logs that error and nothing else.

### Confirmation

The unit tests in `crates/seizurecheck-decode/src/flv_metadata.rs` show a file whole with a string
of 1,024 or 2,200 bytes and its own size, and not with a string of 1,023 bytes, another size, a
size with a fraction, metadata without its end marker, a long name, or no `filesize`.

In `crates/seizurecheck-decode/tests/decode/shown_whole.rs`, the test
`an_flv_file_whose_metadata_states_its_size_reads_past_a_string_too_long_for_ffmpeg` decodes
`flvmux-metadata-with-a-string-longer-than-ffmpeg-reads.flv`, three frames that `generate.sh`
writes with `flvmux` to a file, to its 3 frames with no note on its length. The test
`a_file_that_cannot_be_shown_whole_stays_damaged` refuses
`damaged-flvmux-cut-at-a-frame-boundary.flv`, the same file cut where the tag of the third frame
starts, and `written-without-an-index.nut`, three frames written with `-write_index 0`, with the
message FFmpeg logs. The sink tests in `crates/seizurecheck-decode/src/ffi/log.rs` set the error
aside only where it is the only message and the metadata shows the file whole, and read the
metadata only then. `digests.txt` pins all three files.

Run by hand, seizurecheck gave a verdict on the 50-frame `flvmux` file of issue 218 and on one with
AAC sound whose filler is 1,066 bytes, and refused the file of FFmpeg's writer to a pipe with a
keyframe index. None of these files is in the repository.

## Pros and Cons of the Options

### Set the error aside where seizurecheck reads the metadata whole and it states the size of the file

seizurecheck would read the `onMetaData` tag itself and set FFmpeg's error aside where the file is
the size the tag states.

* Good, because the file shows that it is whole, as ADR 0222 asks of every FLV file that states
  its size.
* Bad, because seizurecheck reads AMF0 itself next to FFmpeg, about a hundred lines.

### Set the errors of these writers aside whatever the file states

seizurecheck would set aside "AMF_DATA_TYPE_STRING parsing failed", the two errors of the keyframe
index and "read_timestamp failed." in a NUT file.

* Good, because every complete file of the three kinds would get a verdict.
* Bad, because a file of each kind cut short would pass on the frames it has, and the cut ones
  may hold the flashes.

### Refuse all three, as before

seizurecheck would keep refusing each file whose opening FFmpeg logs an error for.

* Good, because it needs no code.
* Bad, because the default output of `flvmux` would get no verdict, though it shows itself
  whole.

## More Information

The trial files were made with Alpine 3.24's FFmpeg 8.1.3 and GStreamer 1.28.3, and read with
FFmpeg 9.0.2, which seizurecheck links.
