---
status: accepted
date: 2026-11-16
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A stream whose parameter sets describe the colours differently is not read

Narrowed by [ADR 0340](0340-a-sequence-parameter-set-ffmpeg-made-up-counts-only-once-a-slice-uses-it.md):
a sequence parameter set that FFmpeg made up for an H.264 stream counts from the first slice that
uses it, and not when it is read.

Narrowed by [ADR 0614](0614-a-video-whose-colour-tags-change-is-measured-once-in-each-description.md):
a stream whose sets each state every number in which they differ, with one range, is read.

## Context and Problem Statement

seizurecheck takes the colour description of a frame from the tags FFmpeg gives it, and refuses a
file whose frames change their tags (`check_unchanged` in `crates/seizurecheck-decode/src/video_file.rs`).
In H.264 and HEVC the sequence parameter set of a frame states the colours, or states none. FFmpeg
does not give each frame the tags of its own set:

* FFmpeg's H.264 decoder copies the range of a set to its decoder context only when the set has
  a video signal type, and the primaries, transfer function and matrix only when the set states
  them (`colour_description_present_flag`, in `h264_init_ps` in `libavcodec/h264_slice.c`). A
  set without them leaves the tags of the set before. Its decoder also starts from the tags
  `avformat_find_stream_info` found, and FFmpeg's look at the file may reach a later set.
* FFmpeg's HEVC decoder sets the tags of the context from each set as a frame starts, and resets
  those a set does not state (`export_stream_params` in `libavcodec/hevc/hevcdec.c`).
* For both, `fill_frame_props` in `libavcodec/decode.c` gives a frame whose own tags are
  unspecified the tags of the context, once when the frame's buffer is taken and again when the
  frame is handed out. By then the context may hold the tags of a later set, as frames are
  handed out after a delay when they are stored out of order.

So in a stream whose sets differ in whether or how they describe the colours, a frame can carry
the tags of another set than its own, and nothing shows it. A stream of three frames whose sets
state no colours joined to three frames described as BT.709 decodes to six frames tagged
BT.709, and seizurecheck gave it a verdict on those tags
([issue 113](https://github.com/martinfrancois/seizurecheck/issues/113)). How can seizurecheck keep
frames from being read with tags they do not have?

## Decision Drivers

* No verdict on frames read with a colour description they do not have.
* Every file that got a verdict on frames read with their own tags keeps it.
* seizurecheck must be able to show that its reading holds, from FFmpeg's source or from a test.

## Considered Options

* Read every sequence parameter set, and refuse a stream whose sets describe the colours in more
  than one way
* Give each frame the tags of its own sequence parameter set
* Keep the reading as it is

## Decision Outcome

Chosen option: "Read every sequence parameter set, and refuse a stream whose sets describe the
colours in more than one way", because it is the only option whose reading seizurecheck can show
holds for every frame: where all sets describe the colours alike, every set FFmpeg can take the
tags from gives the same ones. This narrows
[ADR 0075](0075-colour-tags-are-taken-as-stated-or-refused-by-name.md): the tags FFmpeg gives the
frames of an H.264 or HEVC stream are taken only where all its sequence parameter sets describe
the colours alike.

* The decoder reads every sequence parameter set of an H.264 or HEVC stream where FFmpeg's
  decoder reads it: in the decoder configuration, in a new configuration a packet brings along,
  and in the packets. It reads each set's video usability information as far as the colours:
  whether it has a video signal type, the range, and whether and how it states the primaries,
  the transfer function and the matrix.
* When a set differs from the first in any of these, or cannot be read that far, the decoder
  ends with the error that it does not read the video (`DecodeError::NotRead`), before FFmpeg
  decodes the packet: in H.264 the packet that holds the set, in HEVC the packet with the first
  slice that uses it. The message names the two descriptions. A set seizurecheck cannot read
  differs from every set, also from another it cannot read, so a misread refuses rather than
  passes. A damaged set is then refused as not read, where FFmpeg would mostly have reported it
  as damage.
* Units FFmpeg passes over do not count: in HEVC those whose header FFmpeg refuses or whose
  layer is 63. A set FFmpeg drops for its conformance window, a scaling list value or a count
  of buffered or reordered pictures counts as one seizurecheck cannot read. A set FFmpeg refuses
  for another field before the colours is not checked here: FFmpeg reports it as an error, and
  that ends the decoding as damage when FFmpeg reads the packet
  ([ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md)).
* For HEVC the sets that count are those the slices of the base layer use. FFmpeg outputs the
  base layer alone by default and exports the tags of its sets alone (`hevc_frame_start` calls
  `export_stream_params` for layer 0), but it keeps the sequence and picture parameter sets of
  all layers in one list each by their number (`decode_nal_unit` in
  `libavcodec/hevc/hevcdec.c`), so a set of another layer can replace one the base layer uses.
  The decoder keeps the last set of each number, and the set each picture parameter set names,
  and takes the description a slice of the base layer reaches. A set of a higher layer that
  takes its picture format from the video parameter set is read in its own shape. The alpha
  layer of an HEVC file with transparency, whose sets state the full range, is passed over.
* A video parameter set of HEVC states no colours, so seizurecheck does not look at it.

### Analysis versions

No version moves, as in [ADR 0185](0185-every-mpeg-sequence-end-code-is-checked-and-a-sequence-header-keeps-its-values.md).
The change alters no verdict that it lets stand, and the pinned results of the fixtures, the
reference set and the real footage stay the same.

### Consequences

* Good, because no H.264 or HEVC frame is read with the tags of another set than its own.
* Good, because a stream whose sets all describe the colours alike, the usual case, is read as
  before.
* Bad, because a stream that joins parts with different colour descriptions gets no verdict,
  also where FFmpeg would have tagged every frame right, such as two parts that both state their
  colours. Before, such a stream ended at the first frame whose tags changed, so it had no
  verdict either.
* Bad, because two sets whose fields differ are refused also where FFmpeg turns them into the
  same tags, such as an HEVC set without a video signal type and one with the narrow range and
  no colours, or a set that states a reserved number FFmpeg reads as unspecified.
* Bad, because the decoder reads more of each sequence parameter set, which must follow FFmpeg's
  reading of the fields before the colours.
* Neutral, because the frame's tags from the container, where the sets state none, are read as
  before: every frame gets them alike.

### Confirmation

`crates/seizurecheck-decode/tests/decode/colour_descriptions.rs` refuses the joins of
`generate.sh` (no colours then BT.709 and BT.709 then none, in H.264 and in HEVC; none then a
full range alone, and BT.709 then BT.601, in H.264) and reads the joins of two parts that
describe the colours alike, in both codecs. The unit tests in
`crates/seizurecheck-decode/src/h264.rs` and `crates/seizurecheck-decode/src/hevc.rs` read the
descriptions of written sets and a configuration record of MP4, and in HEVC a set of another
layer that replaces one the base layer uses, and sets a higher layer uses alone.
`colour_tags_that_change_end_the_decoding` in `tests/decode/refusals.rs` keeps the check of each
frame's tags against the first, on an AV1 stream.

## Pros and Cons of the Options

### Read every sequence parameter set, and refuse a stream whose sets describe the colours in more than one way

The decoder reads the colour description of each set and refuses the stream when two differ.

* Good, because it does not depend on when FFmpeg hands a frame out or how many threads decode.
* Good, because it needs no change to FFmpeg's decoding.
* Bad, because it refuses some streams FFmpeg would have tagged right.

### Give each frame the tags of its own sequence parameter set

The decoder would follow which set each frame uses and set the frame's tags from it.

* Good, because a joined stream would get a verdict.
* Bad, because FFmpeg hands frames out in display order, after a delay that depends on the
  stream and on the threads, and a frame names no parameter set. Only its time stamp could tie
  it to its packet, and a stream without time stamps, such as a bare H.264 stream, has FFmpeg's
  guesses there. seizurecheck cannot show from FFmpeg's source which set each frame was decoded
  with.

### Keep the reading as it is

The decoder would go on taking the tags FFmpeg gives each frame.

* Good, because nothing changes.
* Bad, because a file gets a verdict on colours its frames do not have.

## More Information

FFmpeg 9.0.2. The fixtures join two Annex B streams of libx264 or libx265 byte for byte. x265
writes a video signal type of the narrow range in every set, also where no colours are stated,
so in HEVC "none" reads as "narrow range and no colours".

Of the 539 samples of FFmpeg's test suite with H.264 or HEVC video, one more is refused:
`hevc/atc-sei-reset.hevc`, whose sets go from BT.2020 with the transfer function of ARIB
STD-B67 to none. It decoded to 4 frames before. One more is refused for another reason than
before, `h264/SonyXAVC_LongGOP_green_pixelation_early_Frames.MXF`, whose sets go from a full
range BT.709 description to none: it was refused as damaged further on. All other samples give
the same frames, times and outcomes as `main` at e06bed5, among them five multi-layer HEVC
samples and `hevc/alpha.mp4`, whose alpha layer has sets of its own with the full range. Some
samples differ from run to run on `main` too, in the number of frames before an error or in the
packet an error names. The fixtures, the 29 files of the real footage list and the verdicts of
`cargo xtask real-footage` on its 49 clips are the same too.

An alternative transfer characteristics message (SEI) can change the transfer function FFmpeg
gives the frames of both codecs, and FFmpeg's H.264 decoder keeps it until it is flushed:
[issue 170](https://github.com/martinfrancois/seizurecheck/issues/170). Other codecs whose sequence
headers may state no colours can show the same defect:
[issue 171](https://github.com/martinfrancois/seizurecheck/issues/171).
