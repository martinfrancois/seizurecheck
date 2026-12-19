---
status: accepted
date: 2026-12-07
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A Dolby Vision video whose base layer is compatible with nothing gets no verdict

Narrowed by [ADR 0343](0343-the-stream-ffmpeg-takes-for-the-enhancement-layer-of-a-dolby-vision-pair-gets-no-verdict.md): the stream FFmpeg takes for the enhancement layer of a video in two tracks gets no verdict, whatever its configuration says about a base layer.

Narrowed by [ADR 0423](0423-hevc-frame-metadata-can-identify-dolby-vision-profile-5.md): HEVC without a configuration gets no verdict when frame metadata indicates Dolby Vision profile 5.

## Context and Problem Statement

A Dolby Vision file carries coded pictures, the base layer, and metadata for each frame that
tells a Dolby Vision player how to reshape them into the picture it shows. The file states in a
configuration record which profile it has and, in `dv_bl_signal_compatibility_id`, which kind of
signal the base layer is besides: 1 for HDR10, 2 for SDR, 4 for HLG, 6 for the HDR10 of Ultra HD
Blu-ray, and 0 for none. Profile 5 always states 0: its base layer is in a colour space of
Dolby's own with a PQ-coded brightness channel, the stream's own colour description is left
unspecified, and no player shows the pictures as they are coded.

seizurecheck did not look at the configuration. It read a profile 5 file as a file without colour
tags, BT.709 SDR above 576 lines, and gave a verdict on pictures no player shows
([issue 430](https://github.com/martinfrancois/seizurecheck/issues/430)). The brightness channel is
PQ-coded, so the luminance steps differ from what any display shows, and the two colour channels
are not Cb and Cr, so a saturated red on screen is not red in what seizurecheck measured. Profile
5 is what streaming services encode Dolby Vision in. What should seizurecheck do with a Dolby
Vision file?

## Decision Drivers

* No verdict on pictures no player shows. A missed hazard is the worse error.
* A refusal says what is wrong with the file, so that its user can act on it
  ([ADR 0317](0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md)).
* A verdict must not depend on how one player maps HDR to one screen
  ([ADR 0090](0090-hdr-signals-end-at-their-nominal-peak-and-ignore-their-metadata.md)).
* A file whose base layer a common player shows keeps its verdict.

## Considered Options

* Refuse a video whose configuration says its base layer is compatible with nothing, and measure
  every other Dolby Vision file on its base layer
* Apply the reshaping and measure the Dolby Vision picture
* Refuse every Dolby Vision file
* Keep reading the base layer of every file, with a note in the report

## Decision Outcome

Chosen option: "Refuse a video whose configuration says its base layer is compatible with
nothing, and measure every other Dolby Vision file on its base layer", because it ends the verdict
on pictures nobody sees with a few lines on a record FFmpeg already reads, and keeps the verdict
of the files whose base layer is a picture players show. This narrows ADR 0090, which lets HDR
metadata change nothing: that holds where the pictures under the metadata are a signal a player
shows, and not for a base layer compatible with nothing.

* The decoder reads the Dolby Vision configuration that the container states for the video
  stream: the `dvcC`, `dvvC` or `dvwC` box of MP4 and MOV, the block addition mapping of Matroska,
  and the descriptor of an MPEG transport stream. FFmpeg's readers hand all three on as side
  data of the stream (`AV_PKT_DATA_DOVI_CONF`).
* When `dv_bl_signal_compatibility_id` is 0, the file does not open, with the error that
  seizurecheck does not read the video (`DecodeError::NotRead`). The message says what the
  configuration has as FFmpeg reads it, Dolby Vision, the profile and the field, and that
  seizurecheck does not apply the processing of Dolby Vision and does not measure such a base
  layer. This holds for any codec and any profile whose configuration has the 0.
* A configuration that states profile 5 with any other number contradicts itself, since profile
  5 has no compatible base layer. It is refused with a message that says so. One flipped bit in
  the field of a profile 5 file gives such a configuration.
* A configuration that says the stream holds no base layer (`bl_present_flag` 0) is refused
  first, whatever its profile and compatibility. The enhancement layer of a file with two video
  tracks is such a stream, and its pictures are not what a player shows.
* With any other number the video is read as before, by the colour description of its stream,
  and its Dolby Vision metadata changes nothing, as ADR 0090 says of HDR metadata. The verdict is
  on the base layer.
* A record too short to hold the field is refused as one seizurecheck cannot read. FFmpeg 9.0.3
  writes none.

### Analysis versions

No version moves ([ADR 0329](0329-the-version-numbers-restart-at-the-first-release.md)). A file
whose configuration states the 0, or profile 5, and that had a verdict now has none. No fixture
that existed and no file of the real footage holds a Dolby Vision configuration, so their pinned
results stay the same.

### Consequences

* Good, because a profile 5 file no longer gets a pass or a fail on pictures nobody sees.
* Good, because the files with an HDR10, HLG or SDR base layer keep their verdict.
* Bad, because a profile 5 file gets no verdict at all. Its user must check another encode of the
  programme, such as the HDR10 or SDR version.
* Bad, because the verdict of a file with a compatible base layer says nothing about the picture
  a Dolby Vision player shows, which the metadata can make brighter or darker than the base
  layer. `docs/what-a-pass-does-not-cover.md` says so.
* Bad, because the 0 does not prove what the pictures are. FFmpeg fills in 0 where a
  configuration box ends before the field (`ff_isom_parse_dvcc_dvvc` in
  `libavformat/dovi_isom.c`), and a writer can leave the field at zero. Such a file is refused
  though its base layer may be one a player shows, and the message says what the configuration
  has as FFmpeg reads it and not what the pictures are. A number without a meaning yet, such as
  15, is read on the base layer like the known ones.
* Bad, because seizurecheck reads the video track the ffmpeg program picks, which of two tracks
  that are otherwise alike is the one with the higher bit rate. Where that is the enhancement
  layer track of a file with two video tracks, the file gets no verdict, though its other track
  holds a base layer.
* Bad, because a stream that carries Dolby Vision metadata without a configuration in its
  container is not found: a bare HEVC stream, or a copy whose tool left the box out, is read by
  its own colour description like any stream. The same page says so, and
  [issue 502](https://github.com/martinfrancois/seizurecheck/issues/502) has the case.

### Confirmation

`crates/seizurecheck-decode/tests/decode/dolby_vision.rs` refuses the profile 5 fixtures in MP4
and in Matroska with the message and reads the profile 8 fixtures with an HDR10 base layer in
both, and `lossless.rs` holds the frames of those two against the source. The unit tests in
`crates/seizurecheck-decode/src/dolby_vision.rs` read records of seven profiles with every
compatibility number from 0 to 15, a stream without a base layer and a record cut short. The
decoder tests refuse a fixture for each of the other reasons too: profile 8 with the 0, profile 5
with an HDR10 base layer, and a stream without a base layer. A test in
`crates/seizurecheck-decode/src/ffi/mod.rs` checks that FFmpeg hands on the configuration of the
two profile 8 fixtures, which would be read the same way without it. Another opens each track of
a profile 7 fixture with two video tracks: the track of the base layer is read, and the track of
the enhancement layer is refused. The two tracks hold different pictures, and `lossless.rs` holds
the frames of that file against the picture of the base layer.
`crates/seizurecheck-cli/tests/reports.rs` checks that a profile 5 file gets no verdict and a
profile 8 file with an HDR10 base layer a verdict with the colours of that base layer.

## Pros and Cons of the Options

### Refuse a video whose configuration says its base layer is compatible with nothing, and measure every other Dolby Vision file on its base layer

The decoder looks at three fields of the configuration. It refuses the compatibility 0, profile
5 and a stream without a base layer.

* Good, because it needs no Dolby Vision processing.
* Good, because the files it still reads are measured on pictures a player without Dolby Vision
  shows.
* Bad, because the picture of a Dolby Vision player is not measured for any file.

### Apply the reshaping and measure the Dolby Vision picture

FFmpeg's decoder parses the metadata of each frame, and a library such as libplacebo applies it.

* Good, because profile 5 files would get a verdict, on the picture a Dolby Vision player makes.
* Bad, because the picture depends on the display the player maps to, which no rule set names,
  and seizurecheck would have to pick one.
* Bad, because it adds a rendering library to a decoder that reads samples, and arithmetic that
  must give the same verdict on every platform.

### Refuse every Dolby Vision file

Any configuration would end the reading.

* Good, because no verdict is given on a picture that a Dolby Vision player shows otherwise.
* Bad, because a file whose base layer is plain HDR10 or HLG, which every other player shows,
  loses a verdict that is right for those players.

### Keep reading the base layer of every file, with a note in the report

The report would say that the file is Dolby Vision.

* Good, because nothing is refused.
* Bad, because for profile 5 the verdict is still on pictures nobody sees, in luminance and in
  red, and a note does not make it right.

## More Information

FFmpeg 9.0.3. The fixtures are streams of x265 with the configuration box put into the sample
entry by `generate.sh`, since the pinned encoders write no Dolby Vision: their pictures are the
test picture, and the configuration alone says Dolby Vision. The Matroska files are copies by
the ffmpeg program, which writes the block addition mapping.

FFmpeg's test suite has `mov/dovi-p5.mp4`, ten frames of profile 5 at 1920 by 1080, which may
not be redistributed here. `main` at af564a40 gives it a pass under every rule set as a file
without colour tags. With this record it gets no verdict, with the message above. The suite's
`mov/dovi-p81.mp4`, profile 8 with an HDR10 base layer, is read as BT.2020 with PQ before and
after.

The readers of Matroska and of MPEG transport streams were not tried with a file of their own
making: the Matroska fixtures are copies by the ffmpeg program, and no fixture is a transport
stream.
