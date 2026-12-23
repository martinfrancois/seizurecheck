---
status: accepted
date: 2026-12-23
decision-makers: ["implementing coding agent, under martinfrancois's instruction to bring the milestones to version 1.0.0; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# JPEG 2000 with whole chroma needs a file that says what it is

## Context and Problem Statement

Three JPEG 2000 components of one size can be Y'CbCr 4:4:4 or R'G'B'. The code stream does not say
which. [ADR 0482](0482-the-mxf-track-says-what-the-samples-of-its-jpeg-2000-pictures-are.md) reads it from
the track in MXF. In every other container seizurecheck took R'G'B', FFmpeg's guess, unless the file
stated a matrix of Y'CbCr. A flash of Y'CbCr passed all six rule sets that way in MOV, Matroska and AVI,
and fails one as FFV1 ([issue 898](https://github.com/martinfrancois/seizurecheck/issues/898)).

A JP2 header can say it: its colour specification box names sRGB by the number 16 and sYCC by 18
(Rec. ITU-T T.800, Annex I.5.3.3). It stands in one of two places:

* In front of the code stream in each packet. FFmpeg's encoder writes it there unless it is told
  `-format j2k`. FFmpeg's decoder reads it.
* Once for the track, in the sample description of MOV or MP4. GStreamer's muxer for Motion JPEG 2000
  writes it there. FFmpeg's reader hands the box on, and its decoder does not look at it: Y'CbCr 4:4:4
  from GStreamer came out as R'G'B' although the file says what it is.

What does seizurecheck do with a file that says it in neither place?

## Decision Drivers

* A wrong reading of the colours can hide a flash, and nothing in the report shows it.
* Files as common tools write them keep a verdict.

## Considered Options

* Read both headers and refuse a file that says nothing
* Read a file that says nothing as R'G'B' and name the assumption in the report
* Go by the component transform in the code stream

## Decision Outcome

Chosen option: "Read both headers and refuse a file that says nothing", because the files of FFmpeg's
and GStreamer's defaults say it, and a guess can hide a flash.

* The header of the packet counts before the one of the track. The picture must have been decoded as what
  the header names. A later packet that names something else than the first is refused, because FFmpeg
  keeps the format of the first.
* Where the track's header names sYCC, the decoder is asked for Y'CbCr, as ADR 0482 does for MXF.
* Without a header, R'G'B' counts as said where the file states the matrix of R'G'B', as Matroska does.
* A header that names another colour space, or two, says nothing seizurecheck can use. One that holds a
  colour profile instead of a number does not count as a header.
* A matrix of Y'CbCr beside decoded R'G'B' stays refused, as ADR 0482 has it, also where a header names
  R'G'B'.
* A header that FFmpeg can apply wrongly refuses every picture that goes by it, also a grey one or one with
  subsampled chroma:
  * Channels in another order, or one that is neither a colour nor the opacity after them (`cdef`,
    `cmap`). FFmpeg does not look at the header of a track or at `cmap`. From a packet with opacity in
    front it writes opacity over the first colour, and one channel without a colour makes it forget the
    order of the others.
  * A palette (`pclr`). FFmpeg does not look at one in the header of a track. With one in a packet it
    shows other colours than the file names in several cases: a component of fewer than 8 bits or with a
    sign, a sample past the last entry, and columns in another order. Telling these from the plain case
    takes a check for each, and only FFmpeg is known to write a palette, when it is given pictures with
    one. A picture decoded with a palette is refused in MXF too.
* A track with more than one sample description can have a header for each, and FFmpeg hands over the
  first. Only a header in the packet counts there.

### Consequences

* Good, because a JPEG 2000 picture with whole chroma is measured only as what its file says it is.
* Good, because Y'CbCr 4:4:4 of GStreamer is read as what it is.
* Bad, because R'G'B' as bare code streams in MOV, MP4 or AVI gets no verdict. FFmpeg writes such a file
  with `-format j2k`, or as a copy out of MXF.
* Bad, because JPEG 2000 with subsampled chroma as bare code streams gets no verdict from a track with two
  sample descriptions, though its colours are known. No tool is known to write such a file.
* Bad, because R'G'B' in the order B'G'R' gets no verdict, though FFmpeg reads it rightly from the header
  of a packet with three channels.
* Bad, because JPEG 2000 that FFmpeg wrote from pictures with a palette, such as PNG images with one, gets no
  verdict, though FFmpeg reads its own files rightly.
* Neutral, because the header does not change the matrix or the range that Y'CbCr is read with. FFmpeg's
  encoder names sYCC for every Y'CbCr, also for BT.709 in narrow range.

### Confirmation

`crates/seizurecheck-decode/tests/decode/jpeg2000_whole_chroma.rs` decodes files of FFmpeg and GStreamer
to the levels they were coded with and checks the refusals. The unit tests of
`crates/seizurecheck-decode/src/jp2_header.rs` check the reading of the header, and
those of `crates/seizurecheck-decode/src/ffi/mod.rs` which header counts and what it lets through.

## Pros and Cons of the Options

### Read both headers and refuse a file that says nothing

A small reader walks the boxes of the header up to the number of the colour space.

* Good, because the file says it itself.
* Bad, because a file of bare code streams gets no verdict, though most of them may be R'G'B'.

### Read a file that says nothing as R'G'B' and name the assumption in the report

The picture would keep the colours FFmpeg decoded, and an interpretation would say so.

* Good, because bare R'G'B' keeps its verdict.
* Bad, because a pass of a Y'CbCr file would still be wrong. A reader of the report rarely knows what
  the samples are.

### Go by the component transform in the code stream

The transform is made for R'G'B' (Rec. ITU-T T.800, Annex G), so its use would stand for R'G'B'.

* Good, because each code stream has the field.
* Bad, because it says how the samples were coded, not what they are. FFmpeg's encoder never uses it,
  also not for R'G'B' (`put_cod` in `libavcodec/j2kenc.c`), and nothing keeps another encoder from using
  it on Y'CbCr.
