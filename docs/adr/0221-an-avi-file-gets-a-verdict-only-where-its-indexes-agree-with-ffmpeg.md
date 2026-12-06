---
status: accepted
date: 2026-11-16
decision-makers: ["implementing coding agent, under the owner's autonomy rule of 2026-11-13; the owner has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An AVI file gets a verdict only where its indexes agree with FFmpeg

## Context and Problem Statement

seizurecheck analyses the chunks of an AVI file that FFmpeg reads for the video. Other readers can
take other chunks of the same file, because an AVI file can list its chunks in two indexes and
leaves open where the offsets of one of them count from
([issue 213, Readers can take other chunks of an AVI file for the video than FFmpeg
does](https://github.com/martinfrancois/seizurecheck/issues/213)):

* The old index `idx1` follows the chunks and lists the chunks of every stream. The OpenDML index
  has a part `indx` in the header of each stream, which lists the stream's chunks or points at
  parts `ix00` that do. FFmpeg reads the OpenDML index when the file has one and then does not
  read `idx1` at all (`read_odml_index` and `avi_load_index` in `libavformat/avidec.c`, lines
  290, 1077 and 1838 at FFmpeg 9.0.2). VLC does not load `idx1` in a file with a second `RIFF`
  chunk `AVIX`, and goes by the index with more entries for the stream, by `idx1` when they have
  as many (`AVI_IndexLoad` in `modules/demux/avi/avi.c`, lines 2748 and 2751 at VLC 3.0.21). A
  reader that knows only `idx1` goes by it. VLC numbers the streams it keeps in their order and
  leaves out a stream it cannot set up, such as subtitles of the type `txts` or one whose scale
  is greater than its rate (`Open`, lines 485 to 845), while the chunks of a stream are named by
  its place among all streams. It takes a video stream compressed as `DXSB` for subtitles.
* The offsets of `idx1` count from the tag `movi` before the chunks, and some writers count them
  from the start of the file. FFmpeg lines the first entry up with the first chunk stored after
  `movi` and moves every other entry by as much (`avi_read_idx1`, lines 1679 to 1681). VLC counts
  from `movi` unless the first chunk listed then would not start with the name of a chunk of a
  stream, or the last one would end after the chunks, and then from the start of the file
  (`AVI_IndexFind_idx1`, lines 2512 to 2575).
* FFmpeg reads the chunks in the order they are stored, unless it takes the file for one that is
  not interleaved or the file sets the flag `AVIF_MUSTUSEINDEX`; then it reads them in the order
  of its index. VLC reads each chunk its index lists, with the length the index gives and as
  often as the index lists it, and skips a stored chunk the index leaves out (`Demux_Seekable`,
  lines 1396 to 1430). Once the index of a stream has run out, VLC reads on from the last chunk
  that any index it loaded lists for any stream, chunk by chunk, and shows each chunk of the
  stream it finds (lines 1300 to 1380, 2466 to 2468 and 2767).
  FFmpeg, where it reads in the order of its index, stops where the index ends (`ni_prepare_read`,
  lines 1405 to 1475).
* From input it cannot seek in, such as a pipe or a server that does not serve byte ranges,
  FFmpeg loads no index (`avi_read_header`, lines 1077 and 1078) and reads the chunks in the order
  they are stored, also those of a file it would otherwise read by its index (lines 1105 to 1108).
  It passes over `JUNK`, `idx1`, `indx` and the parts of an index by their length, reads into
  every list `LIST`, and looks for the next chunk byte by byte in any chunk it does not know
  (`avi_sync`, lines 1252 to 1370). VLC also reads the chunks in the order they are stored from
  such input (`Demux_UnSeekable`, chosen at lines 467 to 478).

Files of nine frames of raw video that FFmpeg 8.1.3 wrote into AVI and that the fixture script
then changed show the difference. The column FFmpeg gives the chunks FFmpeg 9.0.2, as seizurecheck
links it, reads; the column VLC those VLC 3.0.21 takes by its source; the last column those a
reader takes that counts the offsets of `idx1` from `movi`, as the AVI documentation states.
Chunks are counted from 1:

| What the file's indexes list | FFmpeg | VLC | A reader of `idx1` |
| --- | --- | --- | --- |
| OpenDML: all 9; `idx1`: chunk 7 for entry 5 | 1 to 9 | 1 to 4, 7, 6 to 9 | 1 to 4, 7, 6 to 9 |
| OpenDML: all 9; `idx1`: all but chunk 5 | 1 to 9 | 1 to 9 | 1 to 4, 6 to 9 |
| `idx1` alone, `AVIF_MUSTUSEINDEX`: 2 to 9 from `movi` | 1 to 8 | 2 to 9 | 2 to 9 |
| `idx1` alone: all but chunk 5 | 1 to 9 | 1 to 4, 6 to 9 | 1 to 4, 6 to 9 |
| `idx1` alone: chunk 4 for entries 4 and 5 | 1 to 4, 6 to 9 | 1 to 4, 4, 6 to 9 | the same |
| `idx1` alone, `AVIF_MUSTUSEINDEX`: all 9, and a copy of chunk 1 stored after `idx1` | 1 to 9 | 1 to 9, 1 | 1 to 9 |
| `idx1` alone, `AVIF_MUSTUSEINDEX`: all 9, chunk 5 for entry 4 and chunk 4 for entry 5 | 1 to 3, 5, 4, 6 to 9 | the same | the same |

Read from a pipe, FFmpeg and VLC take the chunks of each of these files in the order they are
stored: 1 to 9, and in the fifth and sixth file also the copy of chunk 1.

A file whose index gives a chunk another length than the chunk stores is read whole by FFmpeg,
which goes by the stored length, while VLC reads as many bytes as the index gives, of the next
chunks as well. A file of black MPEG-2 pictures whose `idx1` gives some entries the length of a
white picture stored after them passed, and VLC 3.0.23 showed it alternating black and white.

On `main` at 9a3e1d8 each of these files got a verdict for FFmpeg's chunks. The check of
[ADR 0213](0213-mpeg-1-video-in-an-avi-file-shows-each-frame-one-frame-period-after-the-one-before.md),
of each packet against FFmpeg's copy of the index, refuses the last case, but only for MPEG-1
video.

Which AVI files get a verdict, given that readers take their chunks from different indexes?

## Decision Drivers

* The analysis must never see less flashing than a player shows
  ([ADR 0169](0169-a-frame-time-that-does-not-rise-takes-its-decoding-time-one-frame-on.md)).
* seizurecheck refuses a file whose pictures it cannot be sure of rather than guess
  ([ADR 0015](0015-four-step-procedure-for-interpretations.md)).
* The rule holds for every codec an AVI file can carry.
* Every pinned fixture keeps its frames, and AVI files that FFmpeg writes keep their verdict.

## Considered Options

* No verdict where an index a reader goes by lists other chunks than FFmpeg reads
* A verdict for each reading of the file, and the worse one counts
* FFmpeg's chunks alone, as before
* The offsets of `idx1` counted from `movi` only

## Decision Outcome

Chosen option: "No verdict where an index a reader goes by lists other chunks than FFmpeg reads",
because where every index lists the chunks FFmpeg reads, a reader that goes by either shows the
pictures seizurecheck analysed, and where one does not, no rule seizurecheck has says which pictures a
viewer sees.

* When it opens an AVI file, seizurecheck reads `idx1` and the OpenDML index of the video stream
  itself, as VLC reads them, with VLC's rule for where the offsets of `idx1` count from. The
  file gets no verdict, before its first frame, where:
  * VLC leaves out a stream before the video, so it takes the chunks of another stream for the
    video. A video VLC leaves out itself, such as one of less than a frame a second, VLC does not
    show, so it keeps its verdict;
  * the OpenDML index lists other chunks for the stream than `idx1`, or the same chunks with
    other lengths, among the chunks of the first `RIFF` chunk, which are all `idx1` can list;
  * the index VLC goes by gives a chunk another length than the chunk stores, or lists a chunk
    that is not there;
  * the file has an index VLC loads that lists chunks of other streams and none of the video;
  * VLC, reading on from where it does, finds a chunk of the video. seizurecheck reads on as VLC
    does: from the last chunk any index VLC loads lists for any of its streams, subtitles among
    them, or from the first chunk in `movi` where that chunk starts before it, into the lists
    `movi` and `rec ` and the `RIFF` chunks `AVIX` whatever their lengths, and past any other
    chunk;
  * the chunks with data of the index VLC goes by, in its order and as often as it lists them,
    are not the chunks of FFmpeg's index of the stream as FFmpeg read it before it read a packet.
    FFmpeg leaves out a chunk listed again right after itself, which VLC reads twice;
  * or the chunks of the video in the order they are stored are not those the index VLC goes by
    lists, in its order, or a chunk is stored that a reader that reads them in that order does
    not pass over by its length. seizurecheck reads the chunks from the first in `movi` on as such a
    reader does: into the lists `movi` and `rec ` and the `RIFF` chunks `AVIX`, past `JUNK`,
    `idx1`, `indx`, the parts of an index and the chunks of the other streams FFmpeg sets up,
    and past a change of palette FFmpeg reads whole. It takes every other chunk with the number
    of the video and letters in ASCII for one of the video. It refuses at a list of another type,
    at a chunk `##wc`, at a chunk with a number of a stream FFmpeg does not set up, which is any
    but 0 in a DV file, and at any other chunk.
    This is the last check, so a file another check refuses keeps that check's message.
* The check of ADR 0213 holds for every codec: where the file has an index, each packet must be
  the next entry of FFmpeg's copy of the index, at the same decoding time and chunk, and the last
  packet the last entry. It catches a chunk FFmpeg reads that every index leaves out where FFmpeg
  finds a chunk the reading in stored order above does not.
* The messages name the case, and seizurecheck does not read the layout of the file.

The analysis versions stay: the change only refuses files, and every file that keeps a verdict
keeps its frames ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)).

### Consequences

* Good, because a pass on an AVI file holds for FFmpeg's players, for VLC and for a reader that
  goes by either index.
* Good, because a pass on an AVI file also holds where a player reads it from a pipe or a server
  that does not serve byte ranges.
* Good, because no pinned fixture changes but `mpeg1-in-avi-indexing-a-chunk-twice.avi`,
  `mpeg1-in-avi-leaving-its-last-chunk-out-of-its-index.avi`,
  `mpeg1-in-avi-leaving-a-chunk-out-of-its-index.avi` and
  `mpeg1-in-avi-indexing-a-chunk-it-does-not-store.avi`, now refused when they open rather than
  after three or seven frames, and the seventeen new ones. AVI files that FFmpeg 8.1.3 wrote with
  H.264 with B-frames, alone and with MP3 audio, MPEG-4 Part 2 with B-frames, also under the
  code `XVID`, MPEG-2, Motion JPEG, FFV1, HuffYUV and raw video keep their verdict, and so do a
  file of raw video and PCM audio of 1.17 GB with two `RIFF` chunks and an OpenDML index, and
  one of video at half a frame a second. No file of the real footage is an AVI file.
* Bad, because a file gets no verdict where only a reader of `idx1` alone would show other
  pictures, though FFmpeg and VLC show the same.
* Bad, because seizurecheck reads `idx1` whole when it opens an AVI file, 16 bytes per chunk of every
  stream, and the header of every chunk stored from `movi` on, some of them twice.
* Bad, because a file with a chunk of a name no reader knows among its stored chunks, or with a
  list of another type than `movi` and `rec ` after `movi`, gets no verdict, though it may hide
  no chunk of the video.
* Bad, because no fixture reaches the check of each packet any more: each that did is now
  refused when it opens.
* Bad, because a file with a stream VLC leaves out before the video, such as subtitles of the
  type `txts`, gets no verdict.
* Bad, because an `idx1` of more than 100,000,000 bytes, which VLC does not read, leaves seizurecheck
  with no index to compare FFmpeg's with, so such a file, of more than 6 million chunks, gets no
  verdict.
* Bad, because the fixtures hold one `RIFF` chunk each, and no file of a writer other than
  FFmpeg, such as VirtualDub or MEncoder, nor one with lists `rec `, was at hand to check.
* Bad, because a reader with a third rule for the offsets of `idx1` can still take other chunks.
  None is known.

### Confirmation

`an_avi_file_whose_readers_take_other_chunks_of_the_video_than_ffmpeg_is_not_read` in
`crates/seizurecheck-decode/tests/decode/avi_indexes.rs` checks the refusal and the frames before it
of `raw-in-avi-leaving-a-chunk-out-of-its-index.avi`,
`raw-in-avi-whose-index-gives-a-chunk-another-length.avi`,
`raw-in-avi-whose-index-lists-a-chunk-twice-in-a-row.avi`,
`raw-in-avi-whose-idx1-lists-another-chunk-than-its-opendml-index.avi`,
`raw-in-avi-whose-idx1-leaves-out-a-chunk-its-opendml-index-lists.avi`,
`raw-in-avi-whose-idx1-starts-at-its-second-chunk.avi`,
`raw-in-avi-read-by-its-index-storing-a-chunk-after-it.avi`,
`raw-in-avi-read-by-its-index-listing-two-chunks-in-another-order.avi`,
`raw-in-avi-read-by-its-index-storing-a-chunk-of-an-unknown-name.avi`,
`raw-in-avi-read-by-its-index-storing-a-chunk-of-a-stream-it-does-not-have.avi`,
`raw-in-avi-after-audio-that-vlc-leaves-out.avi` and
`raw-in-avi-after-audio-whose-idx1-lists-the-audio-alone.avi`.
`raw_video_in_avi_whose_indexes_list_the_chunks_ffmpeg_reads_decodes_to_the_source` in
`lossless.rs` checks every sample of `raw-in-avi.avi`, `raw-in-avi-with-two-indexes.avi`,
`raw-in-avi-read-by-its-index.avi`,
`raw-in-avi-whose-idx1-offsets-count-from-the-start-of-the-file.avi` and
`raw-in-avi-after-audio.avi`. The unit tests in `crates/seizurecheck-decode/src/avi_indexes.rs`
check VLC's rule for the offsets of `idx1`, the streams VLC keeps, that only a stream before the
video it leaves out refuses the file, the entries it loads, the comparisons, how VLC reads on
past the index, and how a reader takes the chunks in the order they are stored, with the
changes of palette it passes over and the streams FFmpeg sets up. `tests/fixtures/generate.sh`
writes the seventeen fixtures, and
`tests/fixtures/digests.txt` pins them.

## Pros and Cons of the Options

### No verdict where an index a reader goes by lists other chunks than FFmpeg reads

seizurecheck reads both indexes the way VLC does and compares them with each other and with FFmpeg's
index and packets.

* Good, because it covers every codec with one check at the container.
* Good, because it needs no second decoder: FFmpeg still decodes every chunk analysed.
* Bad, because it copies a rule of VLC's, which a later VLC can change.

### A verdict for each reading of the file, and the worse one counts

seizurecheck would decode the chunks of each index as well as FFmpeg's and give the verdict of the
reading that fails.

* Good, because a file whose indexes disagree would still get a verdict.
* Bad, because FFmpeg reads an AVI file one way, so seizurecheck would have to hand it the chunks of
  the other readings itself, a second reader of AVI to keep up.
* Bad, because the report would have to say which reader each verdict holds for.

### FFmpeg's chunks alone, as before

seizurecheck would keep analysing the chunks FFmpeg reads.

* Good, because no file loses its verdict.
* Bad, because the verdict holds only for players built on FFmpeg, and a viewer in VLC can see
  other pictures, as the files of the table show.

### The offsets of `idx1` counted from `movi` only

seizurecheck would take the offsets of `idx1` from the tag `movi`, as the AVI documentation states,
and refuse a file where FFmpeg takes them from elsewhere.

* Good, because the rule is one sentence and no reader's.
* Bad, because a file whose offsets count from the start of the file, which FFmpeg and VLC both
  read the same way, would get no verdict.

## More Information

The FFmpeg source read is tag `n9.0.2`, the version seizurecheck links, and the VLC source tag
`3.0.21`: `modules/demux/avi/avi.c` and `modules/demux/avi/libavi.c` (`AVI_ChunkRead_indx` and
`AVI_READCHUNK_ENTER`). The fixtures come from FFmpeg 8.1.3 in the image
`tests/fixtures/generate.sh` names. The files of the other codecs were written the same way and
checked with the command-line program on this change's branch; they are not fixtures.

Look at this again when FFmpeg's pinned version changes, when VLC changes how it reads an AVI
index, or when an AVI file that a reader shows differently from FFmpeg turns up.
