---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The video stream is the one FFmpeg picks

## Context and Problem Statement

A file can hold several video streams: camera angles, a preview, the same programme at two
sizes. An audio file can hold a cover picture, which FFmpeg presents as a video stream with one
frame. The analysis takes one sequence of frames. Which stream does the decoder read when the
caller names none?

## Decision Drivers

* One run gives one verdict for one stream.
* The choice must be the one a player would most likely show.
* A file with several streams must not be mistaken for a file with one.
* A cover picture is not a video.

## Considered Options

* The stream FFmpeg's own selection picks, with an option to name another
* The first video stream in the file
* Refuse a file with more than one video stream
* Analyse every video stream

## Decision Outcome

Chosen option: "The stream FFmpeg's own selection picks, with an option to name another", because
it is the stream FFmpeg-based players show, and the caller can still reach every other one.

* Without `Options::stream`, the decoder takes the stream `av_find_best_stream` returns. FFmpeg
  prefers a stream marked as default, then the one of which it found more frames while it
  looked at the file, then the higher bit rate.
* FFmpeg ranks attached pictures with the videos. When its pick is an attached picture and the
  file has a video stream, the decoder takes the first video stream of the file.
* `Options::stream` names a stream by its index in the file. An index that is no video stream is
  an error.
* An attached picture is never decoded. A file whose only video stream is one has no video
  stream.
* `VideoInfo::stream` says which stream was read, and `VideoInfo::video_streams` how many the
  file has, so the command can tell the user that others exist.

### Consequences

* Good, because a file with one video stream, which is nearly every file, needs no option.
* Good, because an MP3 or M4A file with cover art is refused as a file without video.
* Bad, because the other streams of a file are not analysed unless the user asks for each. The
  command must say so when `video_streams` is above one.
* Bad, because FFmpeg's preference between two streams is its own and can change with a new
  version.

### Confirmation

`the_default_stream_is_the_one_ffmpeg_picks_and_another_can_be_asked_for` in
`crates/seizurecheck-decode/tests/decode/facts.rs` and `a_picture_attached_to_a_file_is_not_a_video`
in `tests/decode/refusals.rs`. The unit tests of `unattached` in `src/ffi/mod.rs` cover a pick
that is an attached picture, for which no fixture could be made: no writer of the FFmpeg that
makes the fixtures ranks cover art above a video.

## Pros and Cons of the Options

### The stream FFmpeg's own selection picks, with an option to name another

The decoder asks FFmpeg for the best video stream and lets the caller override it.

* Good, because it agrees with `ffplay`, `mpv` and browsers built on FFmpeg for common files.
* Bad, because the rule is not written in this repository.

### The first video stream in the file

The stream with the lowest index would be read.

* Good, because the rule is one line.
* Bad, because the first stream of some files is a thumbnail track or a low-resolution preview.

### Refuse a file with more than one video stream

The user would always have to name the stream.

* Good, because nothing is chosen for the user.
* Bad, because a file with a main stream and a preview would not be checked at all without an
  extra step.

### Analyse every video stream

One run would decode all streams and give a verdict for each.

* Good, because nothing is left out.
* Bad, because the report and the exit code are built for one verdict per rule set, and the work
  multiplies. The command can add it later on top of `Options::stream`.
