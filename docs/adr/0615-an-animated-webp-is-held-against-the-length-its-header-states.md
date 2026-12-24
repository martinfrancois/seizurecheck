---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An animated WebP is held against the length its header states

## Context and Problem Statement

A WebP starts with a RIFF header that states how long the file is (WebP Container Specification, "WebP File
Header"). FFmpeg passes over that number (`webp_anim_read_header` in `libavformat/webp_anim_dec.c`) and reads
frames until the file ends. So an animated WebP cut between two frames, as by a broken download, got a verdict on
the frames that were left, and nothing said that the others were missing
([issue 937](https://github.com/martinfrancois/seizurecheck/issues/937)). A cut inside
a frame was found, except in the first 8 bytes of it.

The number can also be too small. The specification says that a file should hold no data after the stated end and
that a reader may ignore it. libwebp ignores it (`ReadHeader` in `src/demux/demux.c`, version 1.6.0), and FFmpeg
reads the frames that stand there. The number can also be 0: FFmpeg's encoder `libwebp` starts with that and
fills in the length at the end, which it cannot do in a pipe (`libavformat/webpenc.c`). Its encoder
`libwebp_anim` always writes the length. libwebp refuses a file with a 0, and FFmpeg reads it.

What does seizurecheck do with each of these files? The answer narrows
[ADR 0222](0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md).

## Decision Drivers

* A file that was cut gets no verdict, as in every other container that states its length (ADR 0222).
* The analysis sees the frames that a viewer sees.
* A file that viewers show whole keeps its verdict.

## Considered Options

* Refuse a file that is shorter than stated or has frames after the stated end, and pass over other data there
* Refuse every file whose length differs from the stated one
* Analyse the frames up to the stated end
* Only say in the report that the lengths differ

## Decision Outcome

Chosen option: "Refuse a file that is shorter than stated or has frames after the stated end, and pass over other
data there", because it refuses the files whose frames are missing or in doubt and keeps the others.

* A shorter file is refused as damaged once its frames are read, and the message gives both lengths. Where the cut
  is inside a frame, FFmpeg reports the cut frame first, and the message says that. libwebp
  refuses such a file too when it is asked for the whole animation (`WebPDemux`).
* A file with an `ANMF` chunk that ends after the stated end is refused the same way, and the message says where
  that frame ends. A viewer built on libwebp and one built on FFmpeg show different animations there.
* Other data after the stated end changes no picture, so the file keeps its verdict where FFmpeg passes over it, as
  over text, zeros and whole chunks. Where FFmpeg ends with an error there, the file is refused as damaged. It can do
  so at a chunk whose length is 4,294,967,295 and at a metadata chunk that the file cuts short. FFmpeg drops the error
  where the file is so small that it reads all of it while it opens it. A file with an ICC profile there is refused too
  ([ADR 0611](0611-an-animated-webp-or-avif-with-an-icc-profile-is-measured-with-its-colours.md)).
* A stated length of 0 is one that the writer left out. Viewers built on FFmpeg show such a file, so it gets the note of
  [ADR 0217](0217-a-cut-at-a-frame-boundary-of-a-stream-that-states-no-length-is-named.md) and keeps its verdict.

### Consequences

* Good, because a pass no longer hides that frames are missing at the end.
* Bad, because a file that a writer gave a wrong length is refused, also where every frame is there. Encoding
  it anew, for example losslessly with FFmpeg, writes a right length and gives it a verdict.
* Neutral, because the analysis versions stay: a file only loses a verdict
  ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)).

### Confirmation

`a_webp_is_held_against_the_length_its_header_states` in `crates/seizurecheck-decode/src/webp.rs` tests both sides
of the stated end, with frames and with other data.
`an_animated_webp_of_another_length_than_its_header_states_is_damaged`
and the tests on complete files and on files written to a pipe in
`crates/seizurecheck-decode/tests/decode/stated_length.rs` decode real files, and
`an_animated_image_that_is_cut_short_between_two_frames_gets_no_verdict` in `crates/seizurecheck-cli/tests/cli.rs`
runs the command.

## Pros and Cons of the Options

### Refuse a file that is shorter than stated or has frames after the stated end, and pass over other data there

The header is compared with the file, and the chunks are read only when the file is longer.

* Good, because each refusal rests on frames that are missing or that viewers do not agree on.
* Bad, because the chunks of a longer file are read once more.

### Refuse every file whose length differs from the stated one

The two lengths have to be equal.

* Good, because it is the simplest rule.
* Bad, because a file with a few bytes after its end shows the same everywhere and would lose its verdict.

### Analyse the frames up to the stated end

Frames after it are left out, as libwebp does.

* Good, because more files get a verdict.
* Bad, because a viewer built on FFmpeg shows the other frames too, and a flash in them would be missed.

### Only say in the report that the lengths differ

The verdict stays, with a note.

* Good, because no file loses its verdict.
* Bad, because a pass on a file known to be cut says nothing about the missing frames.
