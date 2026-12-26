---
status: accepted
date: 2026-12-20
decision-makers: ["implementing coding agent, on [issue 788, an MP4 whose colr box and H.264 stream state different transfer functions is measured by the stream without a note](https://github.com/martinfrancois/seizurecheck/issues/788); martinfrancois has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A container and a stream that describe the colours differently get no verdict

Narrowed by [ADR 0505](0505-avc-intra-without-parameter-sets-is-read-as-a-stream-without-colour-tags.md):
where FFmpeg decodes the stream with a parameter set it made up, the stream states nothing to compare,
and a container that states the full range is refused for that alone.
[ADR 0506](0506-the-full-range-an-avc-intra-stream-states-is-not-followed.md) does the same with the
full range of a set that an AVC-Intra stream carries itself.

## Context and Problem Statement

A video file can state its colours twice: in the container, such as the `colr` box of MP4 and
MOV, the `Colour` element of Matroska or the descriptor of MXF, and in the coded stream, such as
the video usability information of an H.264 or HEVC sequence parameter set. FFmpeg's demuxers put
the container's tags into the stream's parameters when they read the header, and the decoder's
context starts from those parameters. A decoder that finds tags in the stream puts those on its
frames, and FFmpeg fills a tag the frame lacks from the context (`fill_frame_props` in
`libavcodec/decode.c`, FFmpeg 9.0.2). seizurecheck takes the
tags of the frames, so where both state a tag, it measured by the stream and said nothing about
the container
([issue 788](https://github.com/martinfrancois/seizurecheck/issues/788)).

The two can disagree. In issue 788 an H.264 file tagged BT.709 in both places had only its
stream's transfer function changed to sRGB with `-c copy -bsf:v
h264_metadata=transfer_characteristics=13`. seizurecheck measured it with the sRGB curve, and it
failed WCAG 2.3.1; the same pictures tagged BT.709 in both places passed with the BT.1886 display.
The reverse comes from a common retag: `ffmpeg -i in.mp4 -c copy -color_trc iec61966-2-1 out.mp4`
changes the `colr` box and leaves the stream as it was, and seizurecheck then measured with the
stream's BT.709.

Readers do not agree on which statement wins. A player that shows FFmpeg's frames as tagged
shows the stream's light levels. A reader that takes the container's description over the
stream's shows the container's: libavif, for one, gives the `nclx` box precedence over the
colours of the AV1 stream, as its source says MIAF requires
([libavif's CICP change](https://aomedia.googlesource.com/libavif/+/a0da4a445b6bdd6c22e96f95fea55263c7b08ea7%5E%21/src)).
The light levels a viewer sees then depend on the player. ADR 0192 and ADR 0196 refuse a stream whose own headers
describe the colours in two ways, and nothing compared the container with the stream. What does
seizurecheck do when they disagree?

## Decision Drivers

* The analysis judges the picture a viewer sees, and where players differ, seizurecheck takes the
  strict choice: it refuses a file where they do not agree
  ([ADR 0015](0015-four-step-procedure-for-interpretations.md),
  [ADR 0204](0204-a-file-whose-container-states-a-crop-gets-no-verdict.md)).
* A file is never analysed with a colour description the file contradicts
  ([ADR 0075](0075-colour-tags-are-taken-as-stated-or-refused-by-name.md)).
* A file whose container and stream state the same colours keeps its verdict, also where
  FFmpeg reads one of them through a lossy table.
* The user learns what to change to get a verdict.

## Considered Options

* Refuse the file and name both descriptions
* Measure by the stream and name the container's description as not checked
* Measure with both descriptions and fail a rule set when either fails
* Measure by the container

## Decision Outcome

Chosen option: "Refuse the file and name both descriptions", because the players differ, as they
do for a crop in ADR 0204, and a pass measured with one description would say nothing about a
viewer whose player shows the other. In the usual case nothing changes: FFmpeg's MP4 writer
copies the tags of the stream's parameters into the box, so most of its encodes and copies state
the same colours in both places (measured below).

How it works:

* The decoder reads the colour tags of each stream's parameters right after
  `avformat_open_input`, before `avformat_find_stream_info`, which can replace them with tags a
  decoder finds in the stream. Those are the tags the container states.
* After the first frame is decoded and described, the decoder holds each property the container
  states against the description the frames are measured with, after the rule for missing tags.
  It compares seizurecheck's readings, not FFmpeg's codes: a container that states BT.709 and a
  stream that states SMPTE 170M name curves seizurecheck measures alike, and they agree. A
  container tag seizurecheck has no value for differs from every description. The matrix of an
  R'G'B' picture is not compared, as ADR 0075 never reads it.
* Three transfer functions agree although their readings differ. A container that states the
  BT.2020 curve over frames measured as HLG agrees where the sequence parameter sets of the H.264
  or HEVC stream state that curve and its alternative transfer characteristics messages state
  HLG: the stream keeps the curve for a display without HLG, and the container keeps it too. A
  stream whose parameter sets state HLG, as x265 writes them, has no such curve, and a container
  that states BT.2020 over it is refused
  ([ADR 0197](0197-a-stream-gets-a-verdict-on-its-alternative-transfer-function-only-where-every-part-carries-it.md)).
  In MXF, gamma 2.2 and gamma 2.8 agree with each other, because MXF has one label for both and
  FFmpeg reads it as gamma 2.2. With the constant-luminance matrix, the container's curve must
  also be one the matrix can be undone with, as
  [ADR 0279](0279-bt2020-constant-luminance-keeps-its-reconstruction-curve.md) requires of the
  stream's.
* A container property that differs ends the decoding before any frame with the error that the
  video is not read (`DecodeError::NotRead`). The message names each property both ways, such as
  "the container states the colours with transfer function bt709 and the stream with transfer
  function iec61966-2-1, and players differ in which of the two they show", and asks for the same
  colour tags in both.
* A container that states nothing, or states what the frames are measured with, changes nothing.
  Where the stream states no tag and FFmpeg fills it from the container, the two agree by
  construction.

This narrows ADR 0075: a stated tag is taken as stated only where the container does not state
another value for it.

### Analysis versions

No version moves. The change alters no verdict that it lets stand: it refuses files it did not
refuse before and changes nothing in the others. The fixtures, the reference set and the real
footage keep their results.

### Consequences

* Good, because no verdict rests on colours that only some players show.
* Good, because the `-color_trc` retag of a stream copy, which changes only the container, is no
  longer measured silently by the stream's old tag.
* Good, because the case where FFmpeg's HEVC decoder clears a tag its parameter sets do not state
  is covered too: a container that states PQ over an HEVC stream without colours is refused, where
  it was measured as SDR video.
* Bad, because a file whose container and stream disagree gets no verdict, also where every player
  the user cares about follows one of them. The user has to retag the file.
* Bad, because a container that states the full range in its `colr` box over a stream FFmpeg
  decodes at the narrow range, or the reverse, is refused, and MP4's `nclx` box has no value for
  an unstated range.
* Bad, because FFmpeg itself writes one such file: Motion JPEG encoded from frames tagged with
  the BT.709 matrix gets BT.709 in its MOV, MP4 or Matroska container, and FFmpeg's JPEG decoder
  gives its frames the BT.601 matrix of JPEG (`ff_mjpeg_decode_init` in
  `libavcodec/mjpegdec.c`). Players that follow the container and
  players that follow FFmpeg's frames show other colours, so it is refused like the others.
* Bad, because FFmpeg's DNxHD and DNxHR encoder writes another. A frame of both names its colour
  matrix in its header, and up to version 9.1 the encoder leaves those bits at 0, BT.709, whatever
  the tags say (`dnxhd_write_header` in `libavcodec/dnxhdenc.c`). A file it makes from BT.2020 or
  BT.601 frames is refused. FFmpeg's decoder puts the header's matrix on the frames, so players that
  follow the frames and players that follow the container show other colours here too, and nothing in
  the file tells a 0 the encoder meant from one it left. No option of these versions changes the
  bits, so the way round is another codec, such as ProRes, or another encoder. This is an exception to
  [ADR 0317](0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md),
  which wants a verdict for every finished file a common tool writes
  ([issue 588](https://github.com/martinfrancois/seizurecheck/issues/588)). FFmpeg's
  [commit 6aa7951220](https://github.com/FFmpeg/FFmpeg/commit/6aa7951220fe62d7d119d15c2f855384615856e6)
  of 2026-12-02, in no release yet, writes the matrix or that the header does not state it. Look at
  this point again once files of that encoder are common.
* Neutral, because FFmpeg's MP4 and MOV reader replaces a primaries, transfer or matrix code it
  has no name for with "unspecified" (`mov_read_colr` in `libavformat/mov.c`), so such a code in
  a `colr` box is not compared. FFmpeg writes one when given the number, as with
  `-color_trc 200`, or when it copies a stream that states one, and reading the box again would
  need a parser of its own
  ([ADR 0317](0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md)).
* Neutral, because a container whose reader takes its colours from the packets, such as the
  metadata of enhanced FLV, is not compared: FFmpeg has not read them when the decoder looks.

### Confirmation

`a_container_that_states_other_colours_than_its_stream_is_not_read` and
`a_container_and_a_stream_whose_tags_name_the_same_curve_are_read` in
`crates/seizurecheck-decode/tests/decode/colour_descriptions.rs` decode the copies of
`h264-420-8-bt709.mp4` that `generate.sh` writes: sRGB in the stream only, in MP4 and in
Matroska, sRGB in the container only, the full range in the stream only, and the SMPTE 170M curve
in the stream only, which is read.
`mp4_and_matroska_that_state_another_transfer_function_than_their_stream_get_no_verdict` in
`crates/seizurecheck-cli/tests/reports.rs` runs the command on the MP4 and the Matroska file.
The unit tests beside `container_disagreement` in `crates/seizurecheck-decode/src/colour.rs`
cover a container that states nothing, two codes of one curve, every property at once, a tag the
frames lack, a number without a name, the BT.2020 curve over HLG with and without the fallback in
the parameter sets, the one MXF label of both
gammas, the curve of the constant-luminance matrix and the matrix of R'G'B'. The fixture
`mpeg2-gamma28.mxf` is read, the copy of `hevc-hlg-message-every-sequence.mp4` whose parameter
sets state HLG is not, and the HLG fixtures of
`crates/seizurecheck-decode/tests/decode/alternative_transfer.rs`, whose containers state the
BT.2020 curve, keep their results.

## Pros and Cons of the Options

### Refuse the file and name both descriptions

The decoder compares the container's tags with the description of the first frame and ends with
`NotRead` when a stated property differs.

* Good, because it follows ADR 0204's rule for players that differ and ADR 0192's refusal of
  colours described two ways.
* Good, because the message tells the user which tag to change.
* Bad, because some files a player shows without trouble get no verdict.

### Measure by the stream and name the container's description as not checked

The verdict stays as it is, and the report lists light levels under the container's description
among what is not checked, as
[issue 618, a container that states the other field order](https://github.com/martinfrancois/seizurecheck/issues/618)
does for fields shown in the container's order.

* Good, because every such file keeps a verdict.
* Bad, because a pass could rest on the light levels of one player only, which ADR 0204 rules out.
  The field order of issue 618 is named rather than refused because FFmpeg's own MOV writer states
  the other order in every interlaced ProRes and MPEG-2 file it writes, and that order is wrong.
  Here FFmpeg writes two. For Motion JPEG its own decoder and the container really describe other
  colours. For DNxHD and DNxHR the header is wrong in the files its encoder made up to version 9.1,
  but another encoder can mean the same bits, and a matrix taken wrongly can turn a fail into a pass.

### Measure with both descriptions and fail a rule set when either fails

The analysis would run twice, once with the stream's description and once with the container's.

* Good, because a flash that only one description shows would fail.
* Bad, because every failure, still and count would need to say which description found it,
  which changes the JSON schema and the HTML report, and every such file would be analysed twice.
* Bad, because a pass would still need both, and the case is rare enough that a retag is the
  cheaper fix.

### Measure by the container

The decoder would give the frames the container's tags wherever the container states one.

* Good, because it matches players that follow the container.
* Bad, because it contradicts players that show FFmpeg's frames as tagged, and the frames of a
  stream that states its colours would be measured with tags that stream does not have.

## More Information

FFmpeg 8.1.2, with `ffprobe` for the first frame's tags and a short reader of `colr` boxes, on
test clips of 64 by 32 pixels and on the fixture `h264-420-8-bt709.mp4`:

| How the file was written | `colr` box | First frame |
| --- | --- | --- |
| libx264 from frames tagged BT.709 and full range by `setparams` | `nclx` 1, 1, 1, full | BT.709, full |
| libx264 with the tags given only through `-x264-params` | none | BT.709, full |
| a stream copy of the last file | `nclx` 1, 1, 1, full | BT.709, full |
| a stream copy of the first file with `-color_trc iec61966-2-1` | `nclx` 1, 13, 1, full | BT.709, full |
| a stream copy of the fixture with `h264_metadata=transfer_characteristics=13` | `nclx` 1, 1, 1, narrow | sRGB, narrow |

FFmpeg 9.0.2's MP4 writer writes the box when the stream's parameters state the primaries, the
transfer function and the matrix, or when asked to (`mov_write_video_tag` and
`mov_write_colr_tag` in `libavformat/movenc.c`), with the values of those parameters. Only the
last two rows disagree, and both are retags.

Other encodes with FFmpeg 8.1.2, with tags set on the frames by `setparams`:

| How the file was written | Container | First frame |
| --- | --- | --- |
| Motion JPEG in MOV, BT.709 primaries, transfer function and matrix | `nclc` 1, 1, 1 | matrix bt470bg |
| MPEG-2 in MXF, transfer function bt470bg | transfer function bt470m | transfer function bt470bg |

In FFmpeg 9.0.2, `ff_mxf_color_trc_uls` in `libavformat/mxf.c` gives gamma 2.2 and gamma 2.8 one
label, and the reader takes the first entry, gamma 2.2. The H.264 and HEVC decoders put the
transfer function of an alternative transfer characteristics message in place of the one of the
sequence parameter set (`h264_slice.c` and `hevc/hevcdec.c` in `libavcodec`).

The demuxers that put a container's colour tags into the parameters before
`avformat_find_stream_info` include MOV and MP4 (`mov_read_colr` in `libavformat/mov.c`), Matroska
(`mkv_parse_video_color` in `libavformat/matroskadec.c`) and MXF (`libavformat/mxfdec.c`).

Look at this record again if a camera or an editor is found to write files whose container and
stream disagree, or if the field order of issue 618 gets measured in both orders.
