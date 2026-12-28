---
status: accepted
date: 2026-11-16
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Frames of other codecs get a verdict only where their headers describe the colours alike

Narrowed by [ADR 0200](0200-the-decoder-runs-on-one-thread.md): the decoder runs on one thread,
on which FFmpeg reads a Theora identification header among the packets, so seizurecheck refuses such
a header as not read on every computer. Later records let
some codecs run on several threads again, as the notes on ADR 0200 say. Theora is not one of them.

Narrowed by [ADR 0346](0346-a-png-that-states-a-gamma-ffmpeg-names-no-transfer-function-for-gets-no-verdict.md):
two PNG pictures describe the colours alike only when their colour chunks also stand on the
same side of the picture data.

Narrowed by [ADR 0614](0614-a-video-whose-colour-tags-change-is-measured-once-in-each-description.md):
an AV1 or MPEG-4 Part 2 stream whose headers each state every number in which they differ, with one range, is
read.

## Context and Problem Statement

[ADR 0192](0192-a-stream-whose-parameter-sets-describe-the-colours-differently-is-not-read.md)
refuses an H.264 or HEVC stream whose sequence parameter sets describe the colours in different
ways, because FFmpeg can give a frame the tags of another set than its own. The cause is not
particular to those codecs. `fill_frame_props` in `libavcodec/decode.c` fills the tags a frame
leaves unstated from the decoder context, once when the frame's buffer is taken and again when
the frame is handed out. A decoder that copies a header's colours to the context only when the
header states them leaves the colours of an earlier header there, and the context starts from
the tags `avformat_find_stream_info` found, which can come from a later header. Other codecs
state their colours in headers that can repeat and can leave them out
([issue 171](https://github.com/martinfrancois/seizurecheck/issues/171)). Which of the codecs
seizurecheck decodes have the same defect, and what does seizurecheck do about each?

## Decision Drivers

* No verdict on frames read with a colour description they do not have, as in ADR 0192.
* Every file that got a verdict on frames read with their own tags keeps it.
* Each finding rests on FFmpeg's source or on a file decoded with it.

## Considered Options

* Read the headers of each codec with the defect, and refuse a stream whose headers describe the
  colours in more than one way
* Refuse every stream of a codec with the defect
* Keep the reading as it is

## Decision Outcome

Chosen option: "Read the headers of each codec with the defect, and refuse a stream whose
headers describe the colours in more than one way", because it applies the rule of ADR 0192 to
the codecs where FFmpeg shows the same defect and leaves the usual stream, whose headers all
describe the colours alike, as it was. This narrows
[ADR 0075](0075-colour-tags-are-taken-as-stated-or-refused-by-name.md) for AV1, MPEG-4 Part 2,
PNG and Motion JPEG: the tags FFmpeg gives the frames are taken only where all the stream's
headers describe the colours alike.

* AV1: the decoder reads the colour description of every sequence header, in the decoder
  configuration (an `av1C` record of version 1, or units alone, as `libdav1d_parse_extradata`
  reads it) and in the packets. FFmpeg's decoder is a wrapper of libdav1d, which copies the
  primaries, transfer function and matrix only when `color_description_present_flag` is set
  (`libdav1d_init_params` in `libavcodec/libdav1d.c`).
* MPEG-4 Part 2: the decoder reads the video signal type of every visual object header, in the
  configuration and in the packets. FFmpeg copies the range only when the header has a video
  signal type, and the colours only when it states them (`mpeg4_decode_visual_object` in
  `libavcodec/mpeg4videodec.c`). Frames before the first visual object header count as described
  by none. A visual object of another type than video or still texture, and the visual object
  headers of the simple studio profile, change nothing in FFmpeg, and the decoder passes over
  them.
* PNG, as a container or a list of files holds it with one picture per packet: the decoder
  compares the `cICP`, `iCCP`, `sRGB`, `cHRM` and `gAMA` chunks of every picture with those of
  the first, type and data. FFmpeg copies what they state to the context and leaves the context
  as it is where a picture has none (`populate_avctx_color_fields` in `libavcodec/pngdec.c`). A
  picture whose chunks run past its end is passed over: FFmpeg reports it at error level, which
  ends the decoding as damage
  ([ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md)).
* Animated PNG has one colour description for the whole animation. FFmpeg 9.0.3 reads
  the header on the first frame. Before each frame, `clear_frame_metadata` in
  `libavcodec/pngdec.c` clears the profile and the `sRGB`, `cICP` and `cHRM` flags but
  keeps `gAMA`. With `sRGB` and a gamma of 45,455, `populate_avctx_color_fields` gives
  the first frame the sRGB curve and the next one gamma 2.2. The decoder keeps the
  first frame's four colour tags for every frame of that animation
  ([issue 424, changing colour tags in an animated PNG](https://github.com/martinfrancois/seizurecheck/issues/424)).
* Motion JPEG: the decoder looks for the comment `CS=ITU601` in every picture. FFmpeg's encoder
  writes it in narrow-range pictures, and FFmpeg's decoder takes it as the narrow range for that
  picture and every later one (`mjpeg_decode_com` in `libavcodec/mjpegdec.c`), so a full-range
  picture after one with the comment comes out as narrow range. Every picture must have the
  comment, or none. A picture whose comment comes after its frame header, which
  FFmpeg applies from the next picture on, needs no rule of its own: the first picture comes out
  full range and the next narrow, and seizurecheck refuses a stream whose tags change between frames.
  FFmpeg decodes SP5X and AMV with the same decoder, but writes their headers itself, so a
  comment in their data comes after the frame header too.
* When a header differs from the first, or an AV1 or MPEG-4 header cannot be read as far as its
  colours, the decoder ends with the error that it does not read the video
  (`DecodeError::NotRead`), before FFmpeg decodes the packet. The message names the two
  descriptions, for PNG the chunks of the two pictures, and for Motion JPEG which picture has
  the comment.

This record checks the other codecs seizurecheck has fixtures or real footage of in FFmpeg 9.0.2:

| Codec | Where FFmpeg takes the colour tags from | Defect |
| --- | --- | --- |
| H.264, HEVC | the sequence parameter sets | yes: ADR 0192 |
| MPEG-1, MPEG-2 | the sequence display extension, which seizurecheck's own reader requires to stay the same in every sequence header ([ADR 0186](0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md)) | no |
| VP9 | every key frame and intra-only frame sets the colour space and range of the context (`read_colorspace_details` in `libavcodec/vp9.c`), and a frame takes them when its buffer is taken | no, but for a frame shown again after an intra-only frame: [issue 178](https://github.com/martinfrancois/seizurecheck/issues/178) |
| VP8, lossy WebP | every key frame sets the range, and the BT.601 matrix unless its colour space bit has the reserved value 1 (`vp78_decode_frame` in `libavcodec/vp8.c`) | only for the reserved value: [issue 178](https://github.com/martinfrancois/seizurecheck/issues/178) |
| ProRes | every frame header, before the frame's buffer is taken (`decode_frame_header` in `libavcodec/proresdec.c`) | no |
| Theora | the identification header in the configuration (`theora_decode_header` in `libavcodec/vp3.c`). FFmpeg refuses a header in the packets at error level when it runs frame threads, which it does on a computer with more than one processor. On one processor it reads an identification header there, and reports the comment header that must follow it at error level, so the decoding ends as damage before a frame of the new header | no, but for a stream that leaves the comment header out, on one processor: [issue 178](https://github.com/martinfrancois/seizurecheck/issues/178) |
| VC-1 | the sequence header of the configuration, once; FFmpeg takes no colours from a sequence header in the packets (`vc1_decode_init` in `libavcodec/vc1dec.c`) | no |
| Animated PNG | the header for the first frame, then the gamma if it has one | yes, see above |
| FFV1, GIF, lossless WebP, raw video, WMV2, H.263 | no colours from the stream, or a fixed value | no |

With frame threads, FFmpeg gives its own context the context of the thread that decoded the
frame it hands out (`update_context_from_thread` in `ff_thread_receive_frame`,
`libavcodec/pthread_frame.c`), so threads add no case to the ones above: a frame takes another
frame's tags only through a decoder that keeps them, or through a frame the decoder itself hands
out after a later header.

Among the decoders seizurecheck has no fixture or footage with changing tags of, VVC, Dirac, DPX, QOI,
DDS and IMM5 can give a frame the tags of another picture in the same ways, and so can JPEG-LS, THP and
SMV JPEG, which FFmpeg decodes with its Motion JPEG decoder and which read the comment alike. No encoder
that `generate.sh` uses writes such a stream, so they stay in
[issue 178](https://github.com/martinfrancois/seizurecheck/issues/178), with a row on the page of
what a pass does not cover.

### Analysis versions

No version moves, as in [ADR 0192](0192-a-stream-whose-parameter-sets-describe-the-colours-differently-is-not-read.md).
The change alters no verdict that it lets stand, and the pinned results of the fixtures, the
reference set and the real footage stay the same.

### Consequences

* Good, because no AV1, MPEG-4 Part 2, PNG or Motion JPEG frame is read with the tags of
  another header than its own.
* Good, because a stream whose headers all describe the colours alike is read as before.
* Bad, because a join of parts with different colour descriptions gets no verdict also where
  FFmpeg would have tagged every frame right, such as two AV1 parts that both state their
  colours. Before, such a stream ended at the first frame whose tags changed.
* Bad, because two PNG pictures whose chunks differ are refused also where FFmpeg turns them into
  the same tags, such as a `gAMA` chunk beside an `sRGB` chunk, which FFmpeg does not read.
* Bad, because the decoder reads the AV1 sequence header up to its colours, which must follow the
  fields before them.
* Neutral, because a damaged AV1 or MPEG-4 header is refused as not read, where FFmpeg would
  mostly have reported it as damage.

### Confirmation

`crates/seizurecheck-decode/tests/decode/colour_descriptions.rs` refuses the joins of
`generate.sh`: AV1 and MPEG-4 Part 2 streams without colours joined to streams with BT.709, in
both orders, an MPEG-4 Part 2 stream whose first part has no visual object header, PNG streams
with and without a `gAMA` and a `cICP` chunk, in both orders, and Motion JPEG streams with and
without the comment `CS=ITU601`, in both orders. It reads the joins of two parts that describe
the colours alike. The unit tests in
`crates/seizurecheck-decode/src/av1.rs`, `mpeg4.rs`, `png.rs` and `mjpeg.rs` read written headers, the
configuration records, the operating points and timing information of AV1, the studio profile
of MPEG-4 and the chunks of damaged pictures. `colour_tags_that_change_end_the_decoding` in
`tests/decode/refusals.rs` keeps the check of each frame's tags against the first, on a ProRes
join.

## Pros and Cons of the Options

### Read the headers of each codec with the defect, and refuse a stream whose headers describe the colours in more than one way

The decoder reads the colour description of each header of these codecs and refuses the stream
when two differ.

* Good, because it is the rule of ADR 0192, with its reasons.
* Bad, because each codec needs a reader of its own.

### Refuse every stream of a codec with the defect

The decoder would refuse every AV1, MPEG-4 Part 2, PNG and Motion JPEG stream as not read.

* Good, because it needs no reader.
* Bad, because it refuses every AV1 and MPEG-4 Part 2 file, two of them in the real footage,
  where the usual stream describes its colours alike throughout.

### Keep the reading as it is

The decoder would go on taking the tags FFmpeg gives each frame.

* Good, because nothing changes.
* Bad, because a file gets a verdict on colours its frames do not have.

## More Information

FFmpeg 9.0.2, with the fixtures made by FFmpeg 8.1.3 in `generate.sh`. On `main` before this
change, five of the new fixtures decoded to six frames with the tags of one part: both AV1 joins,
the MPEG-4 join with BT.709 first, the PNG join with the colour chunks first, and the Motion JPEG
join with the comment first, all six frames narrow range. The other joins ended at the first
frame whose tags or pixel format changed.

Of the samples of FFmpeg's test suite in the folders `av1`, `av1-test-vectors`, `mpeg4`,
`png1`, `ffmpeg-synthetic`, `mov` and `mkv`, 44 have AV1, MPEG-4 Part 2 or PNG video. All give
the same frames, times and outcomes as `main` at 6c866ab. The fixtures, the 29 files of the real
footage list and the verdicts of `cargo xtask real-footage` on its 49 clips are the same too,
and so are FFmpeg's three Motion JPEG samples `mjpeg/mjpeg_field_order.avi`,
`avid/avid_ntsc_interlaced.avi` and `avid/avidmeridianntsc.mov`.
