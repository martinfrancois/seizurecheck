---
status: accepted
date: 2026-12-23
decision-makers: ["implementing coding agent, under martinfrancois's instruction to bring the milestones to version 1.0.0; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# DNxHD and DNxHR with whole chroma are refused

## Context and Problem Statement

DNxHD and DNxHR (SMPTE ST 2019-1) can store Y'CbCr or R'G'B' with 4:4:4 chroma, as DNxHR 444 does. A
bit in the header of each frame says which. In an R'G'B' frame each macroblock says for itself
whether it is stored as R'G'B' or as Y'CbCr.

FFmpeg 9.0.3, which seizurecheck links, reads the bit the wrong way round and takes the components
of R'G'B' in another order. Its encoder has the same faults, so a file made and read by FFmpeg looks
right. FFmpeg corrected both in
[commit 6aa7951220](https://github.com/FFmpeg/FFmpeg/commit/6aa7951220fe62d7d119d15c2f855384615856e6)
of 2026-12-02, which neither the 9.0 nor the 9.1 branch has.

Two files built by the rules of that commit showed what this does to a verdict. A Y'CbCr flash that
fails five of the six rule sets passed all six, and an R'G'B' flash that fails all six passed all six
([issue 588](https://github.com/martinfrancois/seizurecheck/issues/588)).

What does seizurecheck do with such a file?

## Decision Drivers

* A missed hazard is the worse error. A verdict must be about the colours a viewer sees.
* A common file gets a verdict where the result can be trusted
  ([ADR 0317](0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md)).

## Considered Options

* Refuse every frame with 4:4:4 chroma
* Read only the files that FFmpeg's decoder gets right
* Link an FFmpeg build with the correction now
* Keep the verdict and list the gap as a limit

## Decision Outcome

Chosen option: "Refuse every frame with 4:4:4 chroma", because nothing FFmpeg returns shows whether
the colours are right.

The decoder ends with a not-read error at the first packet whose frame header states 4:4:4 chroma,
before it hands that packet to FFmpeg's decoder. The message names the cause and says to export the
video in another format. FFmpeg decodes the first picture on its own while it opens the file, and
logs an error there for some R'G'B' files. The refusal then replaces that error, so a sound file is
not called damaged. This holds for every codec: where the first packet has something seizurecheck
does not read, that reason replaces the errors of reading ahead. Frames with 4:2:2 chroma are Y'CbCr
and are read as before.

### Consequences

* Good, because no flash passes with the colours of another picture.
* Bad, because files that FFmpeg's own encoder wrote from Y'CbCr, which its decoder reads right, get
  no verdict either.
* Bad, because damage in the first packet can itself look like something seizurecheck does not read,
  such as an H.264 parameter set with garbled colours. The message then does not say damaged. Such a
  file gets no verdict either way.
* Neutral, because [issue 896](https://github.com/martinfrancois/seizurecheck/issues/896) reads these
  files again with an FFmpeg build that has the correction, and then replaces this record.

### Confirmation

`a_dnxhr_file_with_whole_chroma_does_not_open` in `crates/seizurecheck-decode/tests/decode/dnx.rs`
opens DNxHR 444 files in MOV and in MXF.
`a_dnxhr_file_with_rgb_is_not_called_damaged` in `crates/seizurecheck-cli/tests/dnxhr.rs` runs the
command on an R'G'B' one, with one thread and with four. The other DNxHD and DNxHR fixtures in
`dnx.rs` keep their frames.

## Pros and Cons of the Options

### Refuse every frame with 4:4:4 chroma

The decoder looks at the bit for the sampling in each frame header and ends the decoding there.

* Good, because it takes one bit of the header.
* Bad, because it refuses files that would get the right verdict.

### Read only the files that FFmpeg's decoder gets right

FFmpeg 9.0.3 reads a file right where the bit is set and every macroblock is stored as Y'CbCr.

* Good, because files of FFmpeg's own encoder would keep their verdict.
* Bad, because it takes the whole coded picture to know that for every macroblock. FFmpeg logs an
  error where none of them is stored as Y'CbCr, once in a process, and logs nothing where only some
  are.

### Link an FFmpeg build with the correction now

The build that seizurecheck links would apply FFmpeg's commit as a patch.

* Good, because every such file would get a verdict.
* Bad, because it needs a new build of the libraries for every platform, and FFmpeg's correction is
  in no release yet. Issue 896 has this step.

### Keep the verdict and list the gap as a limit

`docs/what-a-pass-does-not-cover.md` would name DNxHD and DNxHR with 4:4:4 chroma.

* Good, because no file loses its verdict.
* Bad, because a flash would pass, and the report would not say so.
