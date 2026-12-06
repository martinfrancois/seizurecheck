---
status: accepted
date: 2026-11-18
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Fragmented MP4 box sizes show cuts inside a box

## Context and Problem Statement

FFmpeg 8.1.3 wrote a 48-frame MP4 without a Movie Extends Header (`mehd`). The whole file failed
WCAG 2.3.1. Cutting it after one or two fragments, cutting it in the second fragment's audio,
or changing the second media data box's size made seizurecheck pass the prefix without a note.
A second reproduction kept a nonzero `mehd` and cut at a fragment boundary. The cut passed
at 0.24 s without a note, while the intact fixture's video lasts 0.36 s. Both headers give
440 ms for the whole movie. How much of the missing data can the decoder establish from the
remaining bytes? [Issue 240](https://github.com/martinfrancois/seizurecheck/issues/240),
[issue 247](https://github.com/martinfrancois/seizurecheck/issues/247)

## Decision Drivers

* A pass must disclose when the original video length is unknown.
* The decoder must refuse a file whose box sizes show damage, even when every video sample
  FFmpeg reads is intact.
* The random access index is optional. A complete file and a cut between complete fragments
  can each lack it.

## Considered Options

* Check box sizes and report unstated length
* Require a random access index
* Report unstated length alone

## Decision Outcome

Chosen option: "Check box sizes and report unstated length", because a box size is an
independent byte bound, and the duration FFmpeg derives from the fragments it sees measures
only the data still present.

When the Movie Box contains a Movie Extends Box, read the top-level box headers by size.
A header cut short, a size smaller than the header, or a box beyond EOF ends decoding as
damaged. A top-level box with size zero extends to EOF. Use the unstated-length note of
ADR 0217 when decoding reaches the end. A nonzero `mehd` gives the presentation duration
of the longest track. Audio or another video track can run longer than the selected video.
The decoder has no independent check of the selected track's total duration for fragmented
MP4. An `mfra` helps seek to fragments and gives no assurance that the file holds every frame
of the selected track.

The summary and HTML say that the selected video stream has no verified total length or
frame count. The JSON keeps `video.unstated_length` and its existing fields.

### Consequences

* Good, because a cut inside a sized media data box is visible even where it cuts only audio.
* Good, because a recording that ends between complete fragments gets a verdict on the
  frames it holds, with the same coverage note whether or not it has a movie-wide duration.
* Neutral, because the decoder leaves the analysis of decoded frames and its versions as they
  were. A damage refusal yields no verdict.
* Bad, because a bad size that still leaves a well-formed chain of boxes can hide a fragment.
  The length note still applies. The box check does not validate fragment sample offsets.
* Neutral, because an intact fragmented MP4 gets the note too. Even its surviving metadata
  is insufficient to verify the selected track's completeness.

### Confirmation

Run `ci/run cargo test --locked -p seizurecheck-decode --test decode fragmented_mp4`. The tests
cover boundary cuts, a cut in audio, malformed box sizes, a random access index and an
EOF-sized media data box. Both the intact `mehd` fixture and the cut retaining its header get
the note. The CLI test `a_fragment_cut_with_a_movie_duration_still_names_the_unverified_video_length`
pins the same note in the summary and JSON.

## Pros and Cons of the Options

### Check box sizes and report unstated length

Walk top-level box headers and reuse the decoder's existing damage error and length note.

* Good, because both branches rely on statements the file actually makes.
* Bad, because the decoder does one pass over box headers, seeking over their payloads.

### Require a random access index

Refuse fragmented MP4 when the file lacks an `mfra` box.

* Good, because it refuses the reported cuts that remove FFmpeg's trailer.
* Bad, because writers can omit that optional index from a complete file. The index also does
  not state the original duration.

### Report unstated length alone

Give the length note to fragmented MP4 and rely on FFmpeg to detect damaged boxes.

* Good, because it still describes a cut between complete fragments.
* Bad, because the reported audio cut and broken sizes decoded to a prefix without an FFmpeg error.

## More Information

ISO/IEC 14496-12:2015 describes the total duration in section 8.8.2 and the optional random
access index in section 8.8.9. FFmpeg exposes `skip_trailer` to omit the index.
[FFmpeg MOV muxer](https://github.com/FFmpeg/FFmpeg/blob/n8.1.3/libavformat/movenc.c)
