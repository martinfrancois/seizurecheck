---
status: accepted
date: 2026-11-16
decision-makers: ["orchestrating and implementing coding agents, under martinfrancois's autonomy rule of 2026-11-13; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The crop a stream states is applied exactly

## Context and Problem Statement

An H.264 stream states a crop in its sequence parameter set, an HEVC or VVC stream a
conformance window, and a Theora stream the offset of its picture. FFmpeg's decoders of these
and of AGM put it in the frame's `crop_*` fields, and `libavcodec` applies it after it decodes
each frame (`apply_cropping` in `libavcodec/decode.c` at FFmpeg 9.0.2).
[ADR 0081](0081-rotation-and-pixel-shape-are-reported-not-applied.md) relies on that: "Cropping
that the video stream itself states is applied by FFmpeg's decoders, as always."

That holds for the top, right and bottom edges only
([issue 199](https://github.com/martinfrancois/seizurecheck/issues/199)). Without the codec flag
`AV_CODEC_FLAG_UNALIGNED`, `av_frame_apply_cropping` (`libavutil/frame.c`) moves the left edge
of the crop left until every plane starts on a multiple of 32 bytes. For 8-bit 4:2:0 video, a
left crop of fewer than 64 pixels is dropped, and of more, rounded down to a multiple of 64. An
H.264 stream of 64 by 32 coded samples that crops 2 columns at the left, 2 rows at the top and 4
at the right and the bottom is a picture of 58 by 26 from column 2; seizurecheck analysed 60 by 26
from column 0, so a flash in the 2 left columns counted and the other flashes covered a smaller
share of the frame. libtheora's example encoder centres a picture whose width is not a multiple
of 16, so a Theora stream 852 pixels wide is coded 864 wide with 6 columns cropped at the left.

Players differ here too. The ffmpeg program 8.1.3 crops each frame itself without the
alignment (`fftools/ffmpeg_dec.c`), and so does mpv 0.41.0 with `--vd-apply-cropping=no`. ffplay
8.1.3, and mpv with its default `--vd-apply-cropping=yes`, show the 60 columns.

Should seizurecheck analyse the picture the stream defines, the picture FFmpeg's default gives, or
refuse a stream whose left crop FFmpeg does not apply exactly?

## Decision Drivers

* The picture a stream defines is the cropped one; the cropped samples are coded padding or a
  border the encoder hides.
* A flash covers a share of the picture; a wider frame makes every other share smaller, which is
  the side where a pass can be wrong.
* The decoder hands out samples the file stores, without resampling
  ([ADR 0081](0081-rotation-and-pixel-shape-are-reported-not-applied.md)).
* The usual crop, the bottom 8 rows of 1080p H.264, must stay as it is.

## Considered Options

* Set `AV_CODEC_FLAG_UNALIGNED`, so FFmpeg applies the crop exactly
* Crop the planes in seizurecheck
* Give a stream whose left crop is not applied exactly no verdict
* Keep FFmpeg's aligned crop

## Decision Outcome

Chosen option: "Set `AV_CODEC_FLAG_UNALIGNED`, so FFmpeg applies the crop exactly", because it
gives the picture the stream defines with one flag that FFmpeg reads in one place only.

* Until [issue 1029](https://github.com/martinfrancois/seizurecheck/issues/1029), every decoder seizurecheck opens
  had the flag. In FFmpeg 9.0.2 only `apply_cropping` reads it, so it changes no decoded sample, only where the
  planes of a cropped frame start.
* Since that issue, seizurecheck turns the crop off in `libavcodec` and calls `av_frame_apply_cropping` itself, with
  the flag of that function (`AV_FRAME_CROP_UNALIGNED`), as the ffmpeg program does. The frames are the same.
  seizurecheck sees where each frame is cut out, and reads a video whose crop moves without a seek for the still
  pictures of the report
  ([ADR 0613](0613-a-video-whose-shape-changes-is-measured-in-frames-of-the-shape-of-the-screen.md)).
* The frames of a stream that crops at the left are narrower than before by the columns FFmpeg
  kept; frames of streams that crop at the top, right or bottom only, or not at all, stay as they
  were. No fixture other than the new one changed its digest.
* seizurecheck reads the planes through their row strides, so a plane that starts at any byte is
  read the same way.
* H.264, HEVC and VVC crop 4:2:0 and 4:2:2 video in steps of two columns. A Theora stream can
  crop an odd number; FFmpeg then starts the chroma planes at half that number rounded down, so
  chroma and luma are one column apart, as in the output of the ffmpeg program.
* ffplay and mpv with its default show up to 63 more columns at the left than seizurecheck analyses.
  A flash there is on their screen, so the row in `docs/what-a-pass-does-not-cover.md` stays,
  under what a player may show differently.

Each rule set's analysis version goes up by one, because a file whose stream crops at the left
can get another verdict ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)).

### Consequences

* Good, because the analysed picture is the one the stream defines, as a decoder that follows
  the standard gives it.
* Good, because a flash in the cropped border no longer counts, and the other flashes are
  measured against the picture the stream defines.
* Bad, because a viewer of ffplay or of mpv with its default settings sees up to 63 columns that
  seizurecheck does not analyse.
* Neutral, because no cost of the flag stood out. On 125 frames of 3840 by 2160 H.264 that crop
  8 columns at the left, three runs of seizurecheck took 319 to 334 CPU seconds without the flag and
  316 to 327 with it: the difference is within the spread of the runs. Both were release builds
  of this change, one without the flag, with FFmpeg 9.0.2 on an Intel Core Ultra 9 285. The
  machine stayed busy for 50 minutes, so CPU seconds of runs at a lower priority are compared,
  not the time on the clock.

### Confirmation

`the_crop_a_stream_states_is_applied_exactly_also_at_the_left_edge` in
`crates/seizurecheck-decode/tests/decode/facts.rs` reads the fixture
`stream-crop-over-a-flashing-left-edge.mkv`: four frames of 58 by 26 whose rows start at column
2, though the 2 cropped columns flash.

## Pros and Cons of the Options

### Set `AV_CODEC_FLAG_UNALIGNED`, so FFmpeg applies the crop exactly

seizurecheck opens every decoder with the flag, and `av_frame_apply_cropping` applies the stream's
crop at the exact column.

* Good, because FFmpeg keeps doing the cropping, with its checks of the crop against the frame.
* Good, because nothing else in decoding reads the flag.
* Bad, because the planes of a frame cropped at the left start at addresses that are not
  aligned, which matters only to code that assumes alignment.

### Crop the planes in seizurecheck

seizurecheck would read the `crop_*` fields itself, with FFmpeg's cropping turned off, and copy the
planes from the exact column.

* Good, because seizurecheck would decide every step.
* Bad, because it repeats what `av_frame_apply_cropping` does, with its rounding of chroma
  offsets and its checks.

### Give a stream whose left crop is not applied exactly no verdict

seizurecheck would refuse a stream whose left crop FFmpeg rounds, as it refuses a crop the container
states ([ADR 0204](0204-a-file-whose-container-states-a-crop-gets-no-verdict.md)).

* Good, because no verdict would rest on one of two pictures players show.
* Bad, because the stream's crop is part of the coded picture in these codecs, not a request to
  a player as a container crop is, so the picture the stream defines is known.

### Keep FFmpeg's aligned crop

The decoder would stay as it was, and the record would say that up to 63 columns at the left are
analysed.

* Good, because ffplay and mpv with its default show those columns.
* Bad, because the analysed frame is wider than the picture the stream defines, so a flash in the
  picture covers a smaller share of the analysed frame than of that picture.

## More Information

The trial files of issue 199 and the scripts that made them were scratch files and are not in the
repository. The fixture comes from `crates/seizurecheck-decode/tests/fixtures/generate.sh`.
