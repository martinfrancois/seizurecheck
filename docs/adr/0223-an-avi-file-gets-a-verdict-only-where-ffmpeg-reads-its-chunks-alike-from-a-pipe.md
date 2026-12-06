---
status: accepted
date: 2026-11-17
decision-makers: ["implementing coding agent, under the owner's autonomy rule of 2026-11-13; the owner has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An AVI file gets a verdict only where FFmpeg reads its chunks alike from a pipe

## Context and Problem Statement

seizurecheck analyses the chunks of an AVI file that FFmpeg reads from the file. The header `RIFF`
of an AVI file gives the size of the file. FFmpeg holds each chunk it reads in the order they
are stored against a length (`avi_sync` in `libavformat/avidec.c`, line 1275 at FFmpeg 9.0.2):
a chunk it takes must end within that length, and where a chunk does not, FFmpeg looks for the
next chunk byte by byte, inside that chunk. From the file, the length is that of the file, or
the size the header `RIFF` gives plus the header's 8 bytes where that is longer
(`avi_read_header`, lines 533 to 535). From input it cannot learn the length of, such as a
pipe, FFmpeg takes that size plus 8 bytes as the length and holds the chunk's own length
against it, not where the chunk ends. A size of 0 sets no limit.

So where a stored chunk is longer than the size the header `RIFF` gives plus 8 bytes, FFmpeg
takes it whole from the file and, from a pipe, searches it for chunks stored inside it. ADR 0221
covers the reading in stored order where the file has an index, and refuses a file whose
stored chunks need a search there; a file without an index it does not check
([issue 222, FFmpeg reading an AVI file from a pipe finds chunks inside a chunk longer than the
RIFF size](https://github.com/martinfrancois/seizurecheck/issues/222)).

A file of nine frames of raw video without an index whose fifth chunk holds 24 alternating
white and black frames, with a size of 40,000 in the header `RIFF`, passed on `main` at
e914fbf: FFmpeg 8.1.3 shows 9 frames reading the file and 33 reading it from a pipe. The fixture
`raw-in-avi-without-an-index-whose-fifth-chunk-holds-the-sixth.avi` has chunks of 3,072 bytes, a
size of 3,064, and a fifth chunk given the length of two chunks and a header: FFmpeg 8.1.3 shows
frames 1 to 5 and 7 to 9 reading the file, and frames 1 to 4 and 6 to 9 from a pipe.

Which AVI files get a verdict, given that FFmpeg reads chunks longer than the size the header
`RIFF` gives one way from the file and another from a pipe?

## Decision Drivers

* The analysis must never see less flashing than a player shows
  ([ADR 0169](0169-a-frame-time-that-does-not-rise-takes-its-decoding-time-one-frame-on.md)).
* seizurecheck refuses a file whose pictures it cannot be sure of rather than guess
  ([ADR 0015](0015-four-step-procedure-for-interpretations.md)).
* AVI files that FFmpeg writes, and the OpenDML file of two `RIFF` chunks, keep their verdict.

## Considered Options

* No verdict where a stored chunk is longer than the size the header `RIFF` gives
* A verdict for each reading, and the worse one counts
* FFmpeg's reading of the file alone, as before

## Decision Outcome

Chosen option: "No verdict where a stored chunk is longer than the size the header `RIFF`
gives", because a writer gives the size of the file there, so no chunk of a whole file is
longer, and where one is, seizurecheck cannot say which chunks a player reading from a pipe shows.

* When it opens an AVI file with or without an index, seizurecheck finds the list `movi` as FFmpeg
  does, inside any list but `INFO` and `ncdt`, and walks the chunks stored from it on as
  ADR 0221 reads them in stored order: into the lists `movi` and `rec ` and
  the `RIFF` chunks `AVIX`, past every chunk FFmpeg passes over by its length, and past a whole
  change of palette. The file gets no verdict, before its first frame, where a chunk it walks
  is longer than the size the header `RIFF` gives plus 8 bytes, FFmpeg takes it from the file,
  and that size is not 0. A list `movi` or `rec ` counts as such a chunk: from a pipe, FFmpeg
  holds it against the size before it looks at its name, and searches a longer one by rules
  that can leave out chunks in it (lines 1275, 1291 and 1356 to 1358). A `RIFF` chunk `AVIX`
  FFmpeg searches byte by byte from the file and from a pipe, and the windows of 8 bytes that
  start in its header mix its length with the names `AVIX` and `LIST`. seizurecheck walks into it
  whatever its length where FFmpeg acts on none of those windows in either reading: a window
  whose name it passes over, reads into or takes for one of its streams, and whose length passes
  that reading's test. Where FFmpeg acts on one, the file gets no verdict where a chunk longer
  than the size still fits after it, as at any search.
* Where both readings search byte by byte, at a chunk of a name FFmpeg does not take, a list of
  another type, a chunk `##wc` or a change of palette FFmpeg does not read whole, seizurecheck does
  not follow FFmpeg's search. The file then gets no verdict where a chunk longer than that size
  still fits in the file after that point.
* A chunk longer than that size that the file ends inside FFmpeg searches from the file as
  well, so it counts as a search. A shorter one ends the walk: FFmpeg reads it as a packet from
  a pipe and searches it from the file, which belongs to how seizurecheck reads a cut file
  ([issue 190, a cut file's last packet](https://github.com/martinfrancois/seizurecheck/issues/190)).
* The check runs after those of ADR 0221, so a file they refuse keeps their message.

The analysis versions stay: the change only refuses files, and every file that keeps a verdict
keeps its frames ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)).

### Consequences

* Good, because a pass on an AVI file without an index also holds where a player built on
  FFmpeg reads it from a pipe or a server that does not serve byte ranges.
* Good, because no pinned fixture changes but the four new ones. AVI files that FFmpeg 8.1.3
  wrote with H.264, MPEG-4 Part 2, MPEG-2, Motion JPEG, FFV1, HuffYUV and raw video keep their
  verdict, and so does a file of raw video and PCM audio of 1.17 GB with two `RIFF` chunks and
  an OpenDML index, whose chunks in the second `RIFF` chunk are all shorter than the first.
* Bad, because a file without an index with a chunk FFmpeg searches and a size in the header
  `RIFF` shorter than the rest of the file gets no verdict, though both readings may take the
  same chunks.
* Bad, because an OpenDML file whose list `movi` in a later `RIFF` chunk is longer than the
  first `RIFF` chunk gets no verdict. FFmpeg ends each `RIFF` chunk once it passes 1 GB
  (`avi_write_packet` in `avienc.c`), and the first also holds the header and `idx1`, so in its
  files a later list is longer only where its last chunk is longer than the first `RIFF`
  chunk's last chunk, header and `idx1` together.
* Bad, because a later `RIFF` chunk whose length has two neighbouring bytes that read as the number
  of one of the file's streams, such as `00` or `01`, makes FFmpeg act on a window in its header,
  and the file gets no verdict where more than about 1.2 GB of it follows, or where the first `RIFF`
  chunk is longer than that, though FFmpeg's rules on the order of the chunks may read past that
  window in both readings. Two bytes are one stream number of a file of two streams with odds of
  about 1 in 32,768, and three pairs of the length can be such bytes, so about 1 in 11,000 of such
  chunks.
* Bad, because a file whose header `RIFF` gives a size too short for a whole chunk, such as one
  a writer did not finish, gets no verdict, though no chunk may be hidden inside it.

### Confirmation

`an_avi_file_with_a_chunk_longer_than_its_riff_size_is_not_read` in
`crates/seizurecheck-decode/tests/decode/avi_indexes.rs` checks the refusal of
`raw-in-avi-without-an-index-whose-riff-size-is-a-chunk-less-9-bytes.avi` and
`raw-in-avi-without-an-index-whose-fifth-chunk-holds-the-sixth.avi` before their first frame.
`raw_video_in_avi_whose_indexes_list_the_chunks_ffmpeg_reads_decodes_to_the_source` in `lossless.rs`
checks every sample of `raw-in-avi-without-an-index-whose-riff-size-is-0.avi` and
`raw-in-avi-without-an-index-whose-riff-size-is-a-chunk-less-8-bytes.avi`. The unit tests in
`crates/seizurecheck-decode/src/avi_indexes.rs` check the limit at the size plus 8 bytes, the size 0, a
chunk FFmpeg passes over, a list `rec ` held against the size, a `RIFF` chunk walked into, a window
in its header FFmpeg acts on, each search at the size where a longer chunk still fits, a chunk the
file ends inside, and a list `movi` inside another list. `tests/fixtures/generate.sh` writes the
four fixtures, and `tests/fixtures/digests.txt` pins them.

## Pros and Cons of the Options

### No verdict where a stored chunk is longer than the size the header `RIFF` gives

seizurecheck would walk the stored chunks and refuse the file at a chunk longer than the size.

* Good, because one comparison per chunk covers every codec.
* Good, because files a writer finished keep their verdict.
* Bad, because a file with a wrong size and no hidden chunk loses its verdict.

### A verdict for each reading, and the worse one counts

seizurecheck would also decode the chunks FFmpeg finds from a pipe.

* Good, because such a file would still get a verdict.
* Bad, because seizurecheck would have to feed FFmpeg the file as from a pipe and follow its search
  byte by byte, a second decoding of the file.

### FFmpeg's reading of the file alone, as before

seizurecheck would keep analysing the chunks FFmpeg reads from the file.

* Good, because no file loses its verdict.
* Bad, because the verdict does not hold for a player that reads the file from a pipe, as the
  file of 9 and 33 frames shows.

## More Information

The FFmpeg source read is tag `n9.0.2`, the version seizurecheck links. The fixtures come from
FFmpeg 8.1.3 in the image `tests/fixtures/generate.sh` names, and the frames from a pipe were
counted with that FFmpeg reading the fixture from standard input.

Look at this again when FFmpeg's pinned version changes how `avi_sync` holds a chunk against the
length, or when seizurecheck reads cut files otherwise (issue 190).
