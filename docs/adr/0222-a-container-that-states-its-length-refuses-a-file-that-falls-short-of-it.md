---
status: accepted
date: 2026-11-17
decision-makers: ["orchestrating and implementing coding agents, under martinfrancois's autonomy rule of 2026-11-13; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A container that states its length refuses a file that falls short of it

Narrowed by [ADR 0251](0251-flv-tags-must-fit-and-agree-with-their-backward-sizes.md): FLV tag bounds and backward sizes must agree even when the metadata size matches.

Narrowed by [ADR 0304](0304-a-gif-without-its-trailer-and-an-animated-png-without-its-iend-chunk-are-refused-as-cut.md): a GIF without its trailer and an animated PNG without its `IEND`
chunk are refused the same way.

Narrowed by [ADR 0615](0615-an-animated-webp-is-held-against-the-length-its-header-states.md): an animated WebP is held
against the length in its header.

## Context and Problem Statement

A file cut at a packet boundary decodes without an error, and seizurecheck analyses the frames it has
([issue 13](https://github.com/martinfrancois/seizurecheck/issues/13)). For a format that states no
length, the report says so
([ADR 0217](0217-a-cut-at-a-frame-boundary-of-a-stream-that-states-no-length-is-named.md)). AVI,
IVF, FLV, ASF, Ogg and NUT files do state how long the whole file is, once their writer has
written every frame:

* AVI: the main header flags an index, which the writer adds after the last chunk, and the
  stream header's `dwLength` counts the chunks of the stream, empty ones too. FFmpeg's reader
  takes `dwLength` as the stream's frame count, loads the index when it opens a file, and holds
  the end of the `RIFF` list against the file's size (`libavformat/avidec.c`). VLC compares the
  entries of the index with the main header's `dwTotalFrames` and warns of a broken or missing
  index (`modules/demux/avi/avi.c`). A file over 1 GiB has several `RIFF` lists (`OpenDML`), and
  the super index `indx` of the stream header lists where the index of each list starts and its
  size. FFmpeg's reader loads those indexes (`read_odml_index`), and so does VLC's
  (`AVI_ChunkRead_indx` in `modules/demux/avi/libavi.c`).
* IVF: bytes 24 to 27 of the file header count the frames. FFmpeg's reader takes them as the
  frame count and the duration (`libavformat/ivfdec.c`), and GStreamer's `ivfparse` reads them
  too.
* FLV: the `filesize` of the `onMetaData` tag. FFmpeg's writer (`libavformat/flvenc.c`) and
  GStreamer's `flvmux` go back and write the size of the finished file there. FFmpeg's reader
  keeps it with its option `flv_full_metadata`; no reader found holds it against the file.
* ASF: the File Properties Object counts the data packets, which a file not flagged as a
  broadcast stores at one fixed size. FFmpeg's second ASF reader compares the count with the one
  of the Data Object (`libavformat/asfdec_o.c`), and GStreamer's `asfdemux` reads it.
* Ogg: the last page of a stream carries the end-of-stream flag (RFC 3533, section 6). FFmpeg's
  reader keeps the flag of each stream (`libavformat/oggdec.c`), and GStreamer's `oggdemux` ends
  a stream on it.
* NUT: the index sits at the end of the file, and the last 12 bytes point to it. FFmpeg's reader
  looks for it when it opens a file and logs `no index at the end` and an error when it is
  missing (`libavformat/nutdec.c`).

A file cut short of these statements lacks what they promise, and none of it ended the decoding.
Written to a pipe, a writer cannot go back to fill them in: FFmpeg leaves the AVI index flag clear
and writes a guess for `dwLength`, GStreamer leaves both counts at 0, an IVF writer leaves 0 or
FFmpeg's 0xFFFFFFFF, an FLV writer leaves out the size or writes 0, and an ASF writer flags a
broadcast. Ogg and NUT writers set their end marks either way.

How should seizurecheck use what these containers state?

## Decision Drivers

* A cut file must end in an error, as a cut inside a frame does
  ([ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md)).
* No complete file may be refused, whichever writer made it.
* A statement a writer often gets wrong must not refuse a file.
* Each container's reading stays apart from the others, and from the MPEG-1 work on the last
  packet of a recording ([issue 190](https://github.com/martinfrancois/seizurecheck/issues/190)).

## Considered Options

* Hold the file against each container's statement, and note a file whose writer left it out
* Compare the durations the containers state with the frames read
* Note a shortfall and keep the verdicts

## Decision Outcome

Chosen option: "Hold the file against each container's statement, and note a file whose writer
left it out", because each statement used here is exact, both writers of every container in the
trial below fill it in, and a cut falls short of it whatever frames it keeps.

`crates/seizurecheck-decode/src/stated_length.rs` reads each container in a function of its own,
before FFmpeg reads the first packet:

* AVI: the main header, the optional `OpenDML` header, and the stream header and the super index
  of the video stream. Every index the super index lists must lie inside the file. The frame
  count is held against the file where the index flag is set and the `OpenDML` frame count, or
  without one the main header's, equals `dwLength`. Where the flag is clear and the counts
  disagree or are 0, the file states no length. Where the flag is set and the counts disagree, or
  the flag is clear and they agree, no writer of the trial made the file, and it is neither held
  against the count nor noted. Where FFmpeg found no index, every packet read raises the
  highest decoding time, which FFmpeg counts in chunks from `dwStart`, and at the end of the file
  the chunks must reach `dwStart` plus `dwLength`. Where FFmpeg found the index, the file holds
  every chunk it lists, as the check of ADR 0080 already makes sure, and chunks without data after
  the last frame count towards `dwLength` without giving a packet.
* IVF: at the end of the file the packets read must reach the frame count. FFmpeg 2.8 to 6.0 wrote a
  duration in ticks of the time base there instead: the span of the presentation times plus the last
  frame's duration, or plus the average step between frames. A count above that span by at most the
  largest step between two frames is taken as one of theirs. Where a tick is a frame and the frames
  leave no gap, that count is the number of frames read, so it holds no cut back. VP8 frames that
  are not shown are packets of their own, which the count includes.
* FLV: the file must be at least as long as `filesize`, which FFmpeg's reader keeps once seizurecheck
  sets `flv_full_metadata`. The `duration` of the same tag is not used: FFmpeg's writer states
  the length asked for with `-t` when it writes to a pipe, and GStreamer's states the time of the
  last frame.
* ASF: where the file is no broadcast and its packets have one size, the whole packets from the
  first one to the end of the Data Object, or of the file where it ends first, must reach the
  count. A Data Object that states a size under 100 bytes runs to the end of the file, as FFmpeg
  reads it.
* Ogg: the last whole page of the video stream must carry the end-of-stream flag. FFmpeg makes a
  stream of each page that begins one, so the page that begins the video stream names its serial
  number.
* NUT: FFmpeg's reader already logs an error where the index is missing, which ADR 0080 refuses.

Two statements have no second reader that holds a file against them. No FLV reader found
compares `filesize` with the file: seizurecheck holds the file against it anyway, because FFmpeg's and
GStreamer's writers both fill it in exactly, and leave it out or at 0 where they cannot. No NUT
reader in use other than FFmpeg's was found, and seizurecheck adds no reading of NUT: the refusal is
FFmpeg's own error, so its message, `read_timestamp failed.`, does not name the index.

A file that falls short gets the "damaged" error after the last frame it has, read and decoded as
any other. An AVI, IVF, FLV or ASF file whose writer left the statement out gets the note of ADR
0217, which now reads "The file states neither its length nor its number of frames". The JSON field
`video.unstated_length` keeps its shape and meaning, a file that states no length, so the schema
stays at 2.7 ([ADR 0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md)). No
verdict of a complete file and no analysis version changes.

### Consequences

* Good, because every cut of the trial that lost a frame is refused, and no complete file is. The
  trial cut files at every packet boundary with FFmpeg 8.1.3, GStreamer 1.28.3 and vpxenc of
  libvpx 1.15.2 and read each cut through seizurecheck:
  * AVI of FFmpeg, of FFmpeg with empty chunks for dropped frames, and of GStreamer's `avimux`:
    each of the 49 cuts that kept 1 to 49 of 50 frames is refused; the cut that keeps every frame
    and loses only the index passes. 50 cuts each of both writers' output to a pipe pass with the
    note.
  * IVF of VP8, VP9 and VP8 with frames that are not shown, from FFmpeg and from vpxenc: every
    cut that lost a packet is refused, 49 or 51 per file. Output to a pipe gets the note.
  * FLV of FFmpeg (FLV1, H.264 with AAC, and audio longer than the video) and of GStreamer (H.264,
    with AAC, with longer audio): all 49 to 181 cuts per file are refused. Of the FFmpeg file with
    a keyframe index, 39 are refused by the index of ADR 0080 and 10 by the file size. Files
    written to a pipe or with `streamable=true` get the note.
  * ASF of FFmpeg and GStreamer, with and without audio and with longer audio: all 3 to 23 cuts
    per file are refused, and both writers' broadcast files get the note.
  * Ogg of FFmpeg and GStreamer, Theora with and without Vorbis, written to a file and to a pipe:
    every cut that lost a page of the video stream is refused. 9 cuts that lost only pages of
    audio that runs longer than the video pass, with every frame.
  * NUT of FFmpeg: all 50 cuts are refused through FFmpeg's error.
  * An `OpenDML` AVI file of FFmpeg with 180 frames in two `RIFF` lists passes, and a copy cut in
    the second list after its third frame is refused after 176 frames.
  * IVF files of FFmpeg 6.0, VP8 encoded or copied from Matroska and WebM, with even, uneven and
    variable frame times, whose headers state durations: all 7 pass.
* Good, because a file whose statement seizurecheck cannot read, such as an AVI file with a type 1
  DV stream or an Ogg file with bytes between pages, keeps FFmpeg's reading alone.
* Bad, because seizurecheck reads the header of every page of an Ogg file a second time when it
  opens. Next to decoding every frame, this costs little.
* Bad, because three cases the trial showed stay as they were: FFmpeg refuses a complete FLV file
  of GStreamer that pads its metadata with a string longer than FFmpeg reads, and a complete NUT
  file written without an index, and it reads 41 of the 50 frames of GStreamer's ASF files
  without an error. Each needs its own fix
  ([issue 218](https://github.com/martinfrancois/seizurecheck/issues/218),
  [issue 219](https://github.com/martinfrancois/seizurecheck/issues/219),
  [issue 220](https://github.com/martinfrancois/seizurecheck/issues/220)).
* Bad, because some cuts still pass: an IVF file whose time base ticks once a frame, with a gap
  in its frame times, cut where the span with the gap reaches the count; the later streams of a
  chained Ogg file; and an AVI or Ogg file seizurecheck leaves to FFmpeg's reading, such as an AVI
  file whose counts disagree or an Ogg file with bytes between pages.
* Bad, because an AVI file cut right after its last frame loses its index alone, and it passes.
  It has every frame.
* Bad, because an Ogg file that a recording of a live stream stopped before the stream ended has
  no end-of-stream flag, and it is refused, where an AVI, IVF, FLV or ASF file that states no
  length gets the note. Ogg writers set the flag on a pipe too, so only a writer that never
  closed the stream leaves it out, and the recording then ends where the stream was cut.

### Confirmation

`crates/seizurecheck-decode/src/stated_length.rs` has unit tests of each reading. In
`crates/seizurecheck-decode/tests/decode/stated_length.rs`,
`a_file_that_falls_short_of_what_its_container_states_is_damaged` reads the six
`damaged-cut-at-a-frame-boundary` fixtures,
`a_complete_file_of_a_container_that_states_its_length_reads_to_its_end_without_a_note` the
complete files they come from, and `a_file_written_to_a_pipe_states_no_length` the four
`unstated-length-written-to-a-pipe` fixtures. Where `SEIZURECHECK_FOOTAGE` is set, `ci/run` also
reads every harmless clip of the real footage.

## Pros and Cons of the Options

### Hold the file against each container's statement, and note a file whose writer left it out

seizurecheck would read each container's statement itself and end with an error where the file falls
short of it.

* Good, because the statements are exact counts, a size and flags, which no rounding blurs.
* Good, because a writer that cannot fill them in leaves a mark seizurecheck reads, and that file
  gets the note in place of a refusal.
* Bad, because each container needs a reading of its own.

### Compare the durations the containers state with the frames read

FLV, ASF and Ogg readers in FFmpeg give a duration.

* Good, because one comparison would serve every container.
* Bad, because writers state the duration in different ways: FFmpeg's FLV writer states the length
  asked for, GStreamer's FLV and ASF writers state the time of the last frame or add the preroll,
  and FFmpeg drops the ASF duration of a file more than 5% short.

### Note a shortfall and keep the verdicts

seizurecheck would read the same statements and name a shortfall in the report, as ADR 0217 names a
hole in display order.

* Good, because the frames that are there keep a verdict.
* Bad, because the file shows that it was cut, and ADR 0080 refuses every other cut file.

## More Information

The trial files and the probe were scratch files and are not in the repository.
