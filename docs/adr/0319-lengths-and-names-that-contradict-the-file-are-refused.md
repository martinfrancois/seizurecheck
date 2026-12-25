---
status: accepted
date: 2026-12-01
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois]
---

# Lengths and names that contradict the file are refused

## Context and Problem Statement

FFmpeg 9.0.2 reads past some damage in AVI and MXF files without an error, and seizurecheck gave a
verdict on the pictures it read
([issue 371](https://github.com/martinfrancois/seizurecheck/issues/371),
[issue 328](https://github.com/martinfrancois/seizurecheck/issues/328)):

* An AVI chunk whose name is no stream of the file. FFmpeg, reading the chunks in the order they
  are stored, looks for the next chunk byte by byte inside it (`avi_sync` in
  `libavformat/avidec.c`), so the picture in it is never shown.
* An AVI chunk `JUNK` that holds a whole chunk of the video. FFmpeg passes over `JUNK` by its
  length, with the picture in it.
* An AVI chunk or an MXF item whose stated length runs past the end of the file, and a file that
  ends inside the header of one. FFmpeg ends the reading there, or marks the last packet as
  corrupt, without saying that the file ends early. A `JUNK` chunk or an MXF fill item with such
  a length hides every picture after it.
* A decoder that meets a feature FFmpeg does not implement, such as H.264 data partitioning. It
  logs a warning, ` is not implemented. Update your FFmpeg version ...`, and decodes on without
  that part of the stream (`missing_feature_sample` in `libavutil/log.c`).

martinfrancois's policy of 2026-12-01
([ADR 0317](0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md)) asks
seizurecheck to refuse, with the reason in plain words, a file that players would refuse or play with
problems, and a file with structure that no tool writes where a check without large effort finds
it. Which checks catch these files without refusing
files real tools write?

## Decision Drivers

* No valid file from a real tool may be refused.
* Each refusal says what is wrong and at which byte.
* A check stays a few lines, on the bytes FFmpeg reads.

## Considered Options

* Four checks on the chunks, items and log lines FFmpeg reads
* A walk over every item of an MXF file
* Refuse a file with bytes that no packet covers, or whose timestamps or stated frame count
  differ from what was read

## Decision Outcome

Chosen option: "Four checks on the chunks, items and log lines FFmpeg reads", because in the
measurement below they refused 14 of the 51 crafted files `main` passed and none of 419 valid
files, where each general check refused valid files.

The checks:

1. `avi_indexes::contradiction` reads the chunks of the list `movi` once, when the file opens, as
   FFmpeg reads them in the order they are stored: to the end of the list, or to the end of the file
   for a list of length 0 or 0xFFFFFFFF, as writers to a pipe leave it. It reports a chunk FFmpeg
   searches byte by byte, other than a list, by its name; a `JUNK` chunk that holds a whole chunk of
   a stream, with data, at an even offset, with letters VLC knows, such as `dc`, `db` or `wb`, so
   that zero bytes of padding are not taken for one, or a change of palette `pc`, which changes the
   colours of the pictures after it; a chunk or a chunk header the file ends inside; a list or a
   part `AVIX` inside `movi` that states fewer bytes than its type; a list inside 16 others, as the
   walk keeps the lists it is in and follows them no deeper; a chunk that reaches past the end of
   a list `movi` that states its length, or of a list inside it; and a list `movi` that states more
   bytes than the file has after its last whole chunk, not counting a missing byte of padding after
   that chunk. FFmpeg passes over the length of a list inside `movi`, so those two are
   contradictions of the lengths alone; none of the 419 valid files has one.
2. `mxf::contradiction` reads the items from the furthest packet of any stream FFmpeg read, by
   their lengths, to the end of the file. It reports an item whose length passes the end of the
   file, a file that ends inside a key or a length, a length in more than 8 bytes, which FFmpeg
   does not read, and the length byte 0x80 alone, which gives no length and which FFmpeg reads as
   0. Bytes that start no key end it without a finding, and so does a file from which FFmpeg gave
   no packet position. A read that stops short of the length taken when the file opened, as of a
   file that has since shrunk, puts the end of the file where the read stops.
3. The log callback takes the warning FFmpeg logs with the format of `missing_feature_sample`,
   from a decoder for a video stream, as an error: `<decoder>: <feature> is not implemented`.
   The feature is the warning logged just before on the same thread: `missing_feature_sample`
   makes the two calls one after the other.
4. The AVI and MXF findings are given when the reading ends, after the checks of the length a
   container states. At a packet the container marks as corrupt, seizurecheck reads the AVI chunk
   whose data starts at the packet's position, 8 bytes after the chunk, or the MXF item whose
   key starts there. Where the file ends inside it, that replaces the mark; any other finding,
   or a failure to read the file, leaves the mark. A path that is no regular file when seizurecheck
   opens it, such as a pipe, gets neither walk, as seizurecheck would wait for a writer to open it
   again; the one lookup of the file's length at the opening also gives its kind.

### Consequences

* Good, because each of these files is refused with a message that names the chunk or item and
  its byte, as `the file ends inside the AVI chunk at byte 1880, which states 301 bytes and has
  150`.
* Good, because a cut AVI or MXF file whose last packet FFmpeg marks as corrupt now says that the
  file ends inside it, which covers the AVI and MXF part of
  [issue 368](https://github.com/martinfrancois/seizurecheck/issues/368).
* Bad, because a file whose lengths and names still agree while it hides a picture gets a
  verdict: a picture's chunk renamed `JUNK` with its length kept, which real tools also write
  with data, and an MXF item hidden between items that agree. That stays a documented limit.
* Bad, because the AVI walk stops at a list FFmpeg does not read into and at a change of palette
  it does not read whole, and does not read the `RIFF` parts `AVIX` of an OpenDML file, which
  FFmpeg reads by their index. A contradiction after one of these gets no finding. The walk also
  does not search inside a `JUNK` chunk longer than 99,999,992 bytes, the longest VLC reads, so
  that memory stays bounded; it goes on after such a chunk.
* Bad, because FFmpeg's H.264 decoder also reports "Late SEI" as not implemented, an SEI message
  after the slices of a picture with frame threads, so a caller of the library that asks for frame
  threads gets such a stream refused. The command reads the file again on one thread
  ([ADR 0395](0395-frame-threaded-decoding-with-single-thread-fallback.md)), where FFmpeg reads the
  message. None of the 419 valid files is refused for it.
* Neutral, because a refusal at the end of the reading names the frame after the last one the
  decoder returned, and the byte of the last packet read; the message gives the byte of the
  fault.

### Confirmation

`crates/seizurecheck-decode/tests/decode/contradictions.rs` decodes the 20 fixtures `generate.sh`
writes for these checks and pins each whole error, with its frame and packet byte, and two files
written to a pipe that keep every frame. Unit tests in `avi_indexes.rs` and `mxf.rs` cover the
edge inputs: a cut at every byte of a chunk header and of a chunk, and at the end of a chunk
inside the list; a chunk 1 byte past the end of `movi`, of a list `rec ` and of a list around
an empty one; lists of 2, 3 and 4 bytes, of a type FFmpeg reads into or not, and a part `AVIX` of
3; 16 and 17 lists inside one another, and a list `INFO` inside 16;
a missing byte of padding; a list `movi` of length 0 and 0xFFFFFFFF; an empty list; `JUNK`
chunks holding audio, letters VLC does not know, `AC`, a change of palette, a chunk at an odd
offset, an empty chunk
or one longer than the `JUNK` chunk, and `JUNK` chunks of 99,999,992 and 99,999,993 bytes with a
chunk after them; a list FFmpeg does not read into; a change of palette; a cut at every byte of
an MXF key and length; BER lengths in every form, `0x80` and 9 bytes; an MXF file that grew or
shrank after its length was taken; and the chunk or item of a corrupt packet. Run
`cargo test --locked -p seizurecheck-decode`.

## Pros and Cons of the Options

### Four checks on the chunks, items and log lines FFmpeg reads

Each check reads only what FFmpeg reads or logs, and reports only a contradiction between a
stated length or name and the file.

* Good, because they refuse none of the 419 valid files, measured on the final code.
* Good, because each reads chunks, items or log lines seizurecheck already reads, and needs no new
  parser.
* Bad, because it finds only what contradicts the file, not damage that keeps the lengths and
  names consistent.

### A walk over every item of an MXF file

A walk from the header partition over every KLV item, refusing bytes that start no key and fill
items that hold a picture.

* Good, because it would find a picture hidden in a fill item or between items.
* Bad, because professional MXF writers, such as those of Avid, Sony and Grass Valley, vary more
  than the 84 FATE samples measured. An Avid OPAtom file already holds bytes that are no item in
  its header metadata, and the prototype needed a rule for it. A false refusal of a broadcast MXF
  file costs more than the crafted case is worth.

### Refuse a file with bytes that no packet covers, or whose timestamps or stated frame count differ from what was read

General checks of what FFmpeg read against the size, timing and frame count of the file.

* Good, because they would catch damage of any container.
* Bad, because each refused valid files from real tools: bytes no packet covers refused 1 to 154
  of the 419 depending on the bound, a step in the timestamps 27 (7 of them real footage), the
  stated duration 43, and the stated frame count 24.

## More Information

Measured on `main` at c42af22c with the pinned FFmpeg 9.0.2 build, in the CI image on processors
4 to 7. The 419 valid files are the decoder fixtures that got a verdict (286), the FATE MPEG
samples named in `docs/research` that got one (10), FFmpeg's H.264 conformance streams that got
one (4), the real footage (29), the FATE `avi/` and `mxf/` samples that got one (84), and six
files written with FFmpeg 8.1.3 for the issues above. The crafted files are the 51 of issues 12,
193 and 328, of the fixtures of pull requests 321 and 327, and two `unnoticed-` fixtures, that
`main` passed. The general checks caught at most 22 of them. Files that GStreamer 1.28.3 wrote,
with `avimux` and `mxfmux`, to a file and to a pipe, are the controls of issue 328: three of the
four get a verdict on `main` and with these checks. The fourth, the AVI written to a pipe, keeps
the lengths `avimux` writes before it can seek back, and `main` already does not read it, as
FFmpeg and VLC read its index differently.

The final code decodes 418 of the 419 valid files to a verdict. The other is
`gif-transparent.gif` behind an ID3 tag, refused on purpose by
[ADR 0320](0320-a-gif-that-does-not-start-with-its-signature-is-refused.md). It refuses 14 of the
51 crafted files: the data partition of pull request 321, the ten AVI and MXF files of pull
request 327, and three of issue 328 (a chunk renamed `0Xdc` and two fill items with a length past
the end). The other 37 are a picture's chunk renamed `JUNK` and two MXF files with a changed key
byte (the limit and the walk above), two dropped VP8 and VP9 frames of issue 12, the 30 changed
bytes in coded pictures of issue 193, and the two `unnoticed-` fixtures.
Look at this record again when a file from a real tool is refused by one of these checks.
