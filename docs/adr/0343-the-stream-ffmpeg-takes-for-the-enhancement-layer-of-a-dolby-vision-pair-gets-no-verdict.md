---
status: accepted
date: 2026-12-07
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The stream FFmpeg takes for the enhancement layer of a Dolby Vision pair gets no verdict

## Context and Problem Statement

A Dolby Vision video of profile 7 has a base layer and an enhancement layer. A file holds the two
in one video track or in two. The pictures of an enhancement layer track are corrections for the
base layer, and no player shows them alone.

[ADR 0342](0342-a-dolby-vision-video-whose-base-layer-is-compatible-with-nothing-gets-no-verdict.md)
refuses a stream whose configuration says it holds no base layer (`bl_present_flag` 0), which is
what the enhancement layer track of an MP4 file states. In Matroska files the enhancement layer
track often states the flag as 1. FFmpeg's Matroska reader says so in a comment and does not go
by the flag. With ADR 0342 alone such a track was read like a base layer when it was the track
seizurecheck analyses, which is the one the ffmpeg program picks: a Matroska fixture whose first
track has such a configuration got a pass on that track
([issue 514](https://github.com/martinfrancois/seizurecheck/issues/514)). How should seizurecheck
tell the enhancement layer track of a pair?

## Decision Drivers

* No verdict on pictures no player shows. A missed hazard is the worse error.
* A rule that follows what real files state, without a second reader of containers beside
  FFmpeg's.
* A file whose base layer a common player shows keeps its verdict.

## Considered Options

* Refuse the stream FFmpeg names as the enhancement layer of a Dolby Vision stream group
* Refuse every stream of profile 7 that states an enhancement layer, in a file with more than
  one video track
* Analyse the base layer track of a pair in place of the track FFmpeg picks
* Leave it and name the case on the limits page

## Decision Outcome

Chosen option: "Refuse the stream FFmpeg names as the enhancement layer of a Dolby Vision stream
group", because FFmpeg's readers already pair the two tracks, its rule for Matroska was written
for the files that state the flag as 1, and the check is a few lines on what FFmpeg hands on.
This narrows ADR 0342, which measures a Dolby Vision stream with a compatible base layer on that
base layer.

* FFmpeg puts the two streams of a pair into a stream group of the type
  `AV_STREAM_GROUP_PARAMS_DOLBY_VISION` and names the enhancement layer in it (`el_index`).
* When a file opens, after the check of the configuration record of ADR 0342, the decoder looks
  at the groups. If a group of that type names the stream that was picked as its enhancement
  layer, the file does not open, with the error that seizurecheck does not read the video
  (`DecodeError::NotRead`). The message says that FFmpeg takes the stream for the enhancement
  layer of a Dolby Vision video in two tracks, and that a player does not show such pictures
  alone.
* A refusal by the configuration record comes first, so a stream that states no base layer
  keeps the message of ADR 0342.
* The other stream of a pair and a stream in no group are read as before.
* FFmpeg's Matroska reader pairs two tracks when exactly one HEVC track has a configuration with
  profile 7 and `el_present_flag` 1 and the file has exactly one other HEVC track
  (`matroska_parse_dovi_streams` in `libavformat/matroskadec.c`). Its MP4 reader pairs a track
  whose configuration states profile 7, a reshaping stream, an enhancement layer and no base
  layer with the track it refers to (`libavformat/mov.c`).

### Analysis versions

No version moves ([ADR 0329](0329-the-version-numbers-restart-at-the-first-release.md)). A file
whose picked stream FFmpeg takes for such an enhancement layer and that had a verdict now has
none. No fixture that existed is such a file, and no file of the real footage holds a Dolby
Vision configuration, so their pinned results stay the same.

### Consequences

* Good, because the pictures of an enhancement layer that FFmpeg pairs get no verdict, in either
  order of the tracks.
* Good, because seizurecheck keeps no pairing rule of its own.
* Bad, because seizurecheck still analyses the track the ffmpeg program picks, which goes by the
  default flag of the tracks, by the frames it found in each and by the bit rate, and takes the
  first of tracks that are alike in these. Where that is the enhancement layer track, the file
  gets no verdict, though its other track holds a base layer.
* Bad, because FFmpeg's Matroska rule also takes a track that holds both layers for an
  enhancement layer track when the file has exactly one other HEVC track and that track states
  no enhancement layer of profile 7, such as a second camera angle. The track with both layers
  holds a base layer a player shows, and it gets no verdict when it is the track that was
  picked.
* Bad, because an enhancement layer track that says it holds a base layer and that FFmpeg does
  not pair is read like a base layer when it is the track that was picked: FFmpeg pairs nothing
  in a Matroska file with three HEVC tracks, or with two tracks that state an enhancement layer.
  `docs/what-a-pass-does-not-cover.md` says so.

### Confirmation

Two Matroska fixtures hold the same two tracks in either order: one track with a configuration
that states profile 7, an enhancement layer and a base layer in the stream, and one without a
configuration. `crates/seizurecheck-decode/tests/decode/dolby_vision.rs` refuses the file whose
first track has the configuration and reads the other file on its first track, and `lossless.rs`
holds the frames of that file against the source. A test in
`crates/seizurecheck-decode/src/ffi/mod.rs` opens each track of both files: the track with the
configuration is refused and the other is read. A third fixture has the configuration on its one
track and is read, and a test checks that FFmpeg makes no group for it. In a fourth the first
track states no base layer: a test checks that FFmpeg pairs its tracks too, and the decoder test
that the file is refused with the message for the configuration. A unit test builds a group by
hand and checks that only a Dolby Vision group names an enhancement layer, by the place the group
states.

## Pros and Cons of the Options

### Refuse the stream FFmpeg names as the enhancement layer of a Dolby Vision stream group

The decoder asks FFmpeg which stream of a pair is the enhancement layer.

* Good, because it covers Matroska, MP4 and MPEG transport streams with one check.
* Good, because FFmpeg's rule for Matroska does not need `bl_present_flag`, which real files
  state wrongly.
* Bad, because it takes over the cases FFmpeg's rule gets wrong or leaves out, as listed under
  the consequences.

### Refuse every stream of profile 7 that states an enhancement layer, in a file with more than one video track

A rule on the configuration and the number of video tracks.

* Good, because it also covers a Matroska file with three HEVC tracks.
* Bad, because it refuses a track that holds both layers beside any other video track, of any
  codec, which is a wider wrong refusal than FFmpeg's rule makes.

### Analyse the base layer track of a pair in place of the track FFmpeg picks

seizurecheck would move to the other stream of the group.

* Good, because the file would get a verdict on its base layer.
* Bad, because the report says seizurecheck analysed the stream that FFmpeg-based players show,
  and that would no longer hold.

### Leave it and name the case on the limits page

The limits page would say that such a track is measured like a base layer.

* Good, because nothing changes.
* Bad, because a verdict on the pictures of an enhancement layer is a verdict on pictures nobody
  sees.

## More Information

FFmpeg 9.0.3. The fixtures are ordinary streams of x265 with a configuration put on them by
`generate.sh`, since the pinned encoders write no Dolby Vision: no track holds a coded
enhancement layer, and the configuration alone says which track is one. The Matroska files are
copies by the ffmpeg program, which writes the block addition mapping.

FFmpeg's test suite has `mov/dovi-p7.mp4`, a file with two HEVC tracks whose second states
profile 7, a reshaping stream, an enhancement layer and no base layer. Its enhancement layer is
a stream ADR 0342 refuses by the flag.

The pairing of FFmpeg's reader of MPEG transport streams was not tried: no fixture is a
transport stream.
