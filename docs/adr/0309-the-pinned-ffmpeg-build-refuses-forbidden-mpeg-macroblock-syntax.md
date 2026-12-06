---
status: accepted
date: 2026-11-30
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois]
---

# The pinned FFmpeg build refuses forbidden MPEG macroblock syntax

## Context and Problem Statement

seizurecheck reads every header and slice start of MPEG-1 and MPEG-2 video itself
([ADR 0186](0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md)). The
macroblocks inside a slice are FFmpeg's alone.
[Issue 166, MPEG video with zeros over the end of a slice gets a verdict on other pictures](https://github.com/martinfrancois/seizurecheck/issues/166),
found that FFmpeg took an impossible motion code without an error, so a damaged stream got a
verdict on pictures another decoder does not show. The FFmpeg build seizurecheck links has refused
that code since its first patch, and two more patches refuse coefficient arithmetic it cannot do
and a zero quantiser in a macroblock.

The [inventory of macroblock checks](../research/mpeg-macroblock-checks.md) kept four kinds of
value as unverified: the motion type against the picture type, address increments at the end of
a row or a picture, macroblock stuffing in MPEG-2, and the range of the intra DC coefficient.
The issue asks for each of them a test, or the reason why it cannot change a picture, and for a
record of the way.

Complete streams built by hand settled which of them FFmpeg 9.0.2 takes. seizurecheck at `main`
b557dcbd, with the FFmpeg build
[v9.0.2-3](https://github.com/martinfrancois/ffmpeg-decode-static/releases/tag/v9.0.2-3), and the
frames of FFmpeg 8.1.3 held against those of libmpeg2 0.5.1:

| Syntax in the stream | Rule | seizurecheck before | Frames of the two decoders |
| --- | --- | --- | --- |
| Dual-prime prediction in a macroblock of a B picture, in both directions | ITU-T H.262 (02/2000) 7.6.1: dual prime is for P pictures | verdict | differ in that macroblock, by up to 10 of 255 |
| The same in one direction | the same | verdict | the same |
| Dual prime in a P picture with a B picture shown between it and its reference | H.262 7.6.1 | verdict | the same |
| The last slice of a picture ends in an address increment with no macroblock after it, to the end of the picture or past it, MPEG-1 and MPEG-2 | H.262 6.1.2 and ISO/IEC 11172-2 2.4.1: the last macroblock of a slice is not skipped | verdict | the same |
| The same one macroblock short of the end | the same | no verdict | |
| A slice of MPEG-2 that runs or skips over the end of its row | H.262 6.1.2 | no verdict | |
| A skipped macroblock after an intra one in a B picture | H.262 6.3.17 | no verdict | |
| The macroblock stuffing code before a later address increment in MPEG-2 | H.262 6.3.17 and D.9.2: MPEG-2 has no such code | verdict | the same |
| The same before the first increment of a slice | the same | no verdict, seizurecheck's own reading | |
| An intra DC below zero in MPEG-2, at 8 and at 10 bits | H.262 7.2.1: 0 to 2^(8 + intra_dc_precision) - 1 | verdict | the same |
| A DC differential of 9 bits in MPEG-1 | ISO/IEC 11172-2 2.4.2.8: the sizes 0 to 8 | verdict | the same |
| An intra DC below zero in MPEG-1 from differentials of 8 bits or fewer | none found | verdict | the same |
| An intra DC above its range | H.262 7.2.1 | no verdict, since the coefficient patch | differ by up to 255 |

One case shows other pictures in another decoder. FFmpeg averages four predictions for a B
macroblock with dual prime in both directions, and libmpeg2 writes the backward pair over the
forward pair. The others decode alike in the two decoders, but the standards forbid the streams
and say nothing about what a decoder shows for them.

How should seizurecheck treat these streams, and by which way?

## Decision Drivers

* A verdict must not rest on pictures that only one decoder's handling of a forbidden stream
  defines.
* No stream that conforms to the standards may lose its verdict.
* The macroblock layer stays FFmpeg's. ADR 0186 rejected a second macroblock reader.
* One mechanism for every macroblock check, the one of the motion codes.

## Considered Options

* Strict checks in the FFmpeg build seizurecheck links
* Read the motion vectors FFmpeg exports with each frame
* Read macroblocks in seizurecheck's own parser
* Record the cases as a limit and change nothing

## Decision Outcome

Chosen option: "Strict checks in the FFmpeg build seizurecheck links", because it is the only way
that sees every one of these values where FFmpeg reads it, it refuses no conforming stream by
construction, and the build already carries three such patches.

The build [ffmpeg-decode-static](https://github.com/martinfrancois/ffmpeg-decode-static) gets a
fourth patch. With `err_detect=explode`, which seizurecheck always sets, the MPEG-1 and MPEG-2
decoder now returns an error for:

* dual prime in a picture that is not a P picture;
* a picture whose last decoded macroblock is a skipped one;
* an MPEG-2 intra DC below zero;
* an MPEG-1 DC differential outside -255 to 255, which is one of 9 bits or more;
* the macroblock stuffing code in MPEG-2, before the first and before a later address
  increment.

seizurecheck reports each as a damaged file: no verdict, exit code 2 and no report, as for the motion
codes. One case keeps the report it had: the stuffing code before the first address increment of a
slice, which seizurecheck's own reading of the slice start refuses first, as a stream it does not read.
Its own code does not change. `crates/seizurecheck-decode/ffmpeg-pin.toml` names release
[v9.0.2-4](https://github.com/martinfrancois/ffmpeg-decode-static/releases/tag/v9.0.2-4), which
holds the build's patches 0001 to 0004.

Three things get no new check, each for its reason:

* Dual prime in a P picture with B pictures between it and its reference. The arithmetic of
  H.262 7.6.3.6 does not use the distance between the pictures, both decoders gave the same
  frames, and a check would need state across pictures.
* An MPEG-1 intra DC below zero from differentials of 8 bits or fewer. No rule against it was
  found in the MPEG-1 text read, a draft of ISO/IEC 11172-2, and both decoders gave the same
  frames.
* An MPEG-2 slice that leaves its row. No new check was added, because FFmpeg decodes on one
  thread in seizurecheck and its count of decoded macroblocks then reports the next slice start as
  an error. The fixtures pin that.

The values of the inventory that FFmpeg already checked keep their checks.

No analysis version goes up: no verdict that stands is altered ([ADR
0032](0032-tool-version-and-analysis-version-per-standard.md)). The streams that lose their verdict
are forbidden ones, and the pinned results of the fixtures, the reference set and the real footage
stay the same.

### Consequences

* Good, because 15 hand-built streams that got a verdict are now refused as damaged, among
  them the one case measured to decode to other pictures elsewhere.
* Good, because every open row of the inventory now has a test or a stated reason.
* Bad, because a stream from an encoder that breaks one of these rules loses its verdict
  although FFmpeg, and in four of five cases libmpeg2 too, decode it alike. None was found in
  the fixtures, in the MPEG-2 samples of FFmpeg's test suite or in the real footage.
* Bad, because the build now carries four patches to the next FFmpeg version. Nobody has
  sent them to FFmpeg.
  [Issue 15 of the build](https://github.com/martinfrancois/ffmpeg-decode-static/issues/15)
  tracks that, and says when a patch can go.
* Neutral, because decode time does not change: the lowest of 30 runs on five MPEG files
  differs by less than 1% between the two builds.

### Confirmation

`crates/seizurecheck-decode/tests/decode/macroblock_syntax.rs` decodes 37 fixtures: each forbidden
syntax must give the stated `Damaged` error after the stated number of frames, and each control
must decode.
`forbidden_macroblock_syntax_gets_no_verdict_or_fresh_report` and
`the_controls_of_forbidden_macroblock_syntax_get_a_verdict` in `crates/seizurecheck-cli/tests/cli.rs`
check the command. The build's own smoke test decodes 47 such streams strict and lenient, with
one and two slice threads, on every platform it is built for.

No conforming stream lost its verdict in these runs, each made with the build before and after
the patch: all pinned digests of `every_fixture_decodes_to_its_pinned_digest` stayed the same,
and seizurecheck gave the same exit code and the same JSON report for the 23 MPEG-2 samples of
[FFmpeg's test suite](../research/mpeg-samples-of-ffmpegs-test-suite.md) and for the three MPEG
files of the real footage.

## Pros and Cons of the Options

### Strict checks in the FFmpeg build seizurecheck links

A patch to the MPEG decoder of the build returns an error at the place where it reads the
forbidden value, when the caller asked for strict decoding.

* Good, because the check sits where the value is read, so it sees the picture type, the codec
  and the position that the rule depends on.
* Good, because lenient decoding, and the other decoders that share the block reader, stay as
  they are.
* Good, because a move to a new FFmpeg version fails the build until the patches are carried
  over: the build pins the hash of each patched file before and after.
* Bad, because it is one more change to carry, and four of the five checks refuse streams that
  two decoders show alike.

### Read the motion vectors FFmpeg exports with each frame

FFmpeg can attach the motion vectors of a frame to it (`AV_FRAME_DATA_MOTION_VECTORS`).
seizurecheck reads them to check the closed mark of a group
([ADR 0299](0299-the-closed-mark-of-an-mpeg-group-is-checked-through-ffmpegs-motion-vectors.md)),
and here it would look for vectors that no stream can hold.

* Good, because it needs no patch.
* Bad, because an exported vector holds a position, a block size and a direction, and not the
  prediction type. Measured: the vectors FFmpeg exports for the stream with dual prime in a B
  picture and for its twin with frame prediction are the same, entry for entry.
* Bad, because skipped macroblocks at the end of a picture, stuffing and DC values have no
  vector at all.

### Read macroblocks in seizurecheck's own parser

seizurecheck's reading would go on from the slice header through every macroblock.

* Good, because seizurecheck would no longer depend on FFmpeg for these values.
* Bad, because a macroblock ends where its last coefficient ends, so finding the next one
  takes the variable-length tables, the motion vectors and the coefficients of both codecs,
  which is most of a decoder. ADR 0186 rejected it for that reason.

### Record the cases as a limit and change nothing

The limits page would name the five kinds of stream.

* Good, because no stream loses its verdict.
* Bad, because one of them is measured to show other pictures in another decoder, and seizurecheck
  would keep giving a verdict on it.

## More Information

* [ADR 0010 of the build](https://github.com/martinfrancois/ffmpeg-decode-static/blob/main/docs/adr/0010-reject-forbidden-mpeg-macroblock-syntax.md)
  has the patch's own record, and
  [its sample notes](https://github.com/martinfrancois/ffmpeg-decode-static/blob/main/samples/mpeg-macroblock-syntax/README.md)
  the streams and the command that measures them with FFmpeg and libmpeg2.
* [ITU-T H.262 (02/2000)](https://www.itu.int/rec/T-REC-H.262-200002-S/en) for MPEG-2. The
  rules of ISO/IEC 11172-2 were read in its draft international standard of 1991.
* The earlier patches: [ADR 0183](0183-zero-stuffing-is-judged-by-the-order-the-pictures-are-shown-in.md)
  for the motion codes and the zero quantiser, and
  [ADR 0255](0255-typed-unsupported-decoding-is-not-damage.md) for the coefficients.
* Look at this again when a stream from a real encoder is refused by one of the five checks.
  For dual prime, skipped macroblocks and stuffing, the message FFmpeg logs names the check.
