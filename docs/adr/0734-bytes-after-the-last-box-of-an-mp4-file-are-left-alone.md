---
status: accepted
date: 2026-12-30
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Bytes after the last box of an MP4 file are left alone

## Context and Problem Statement

For a video track with an edit list, seizurecheck searches every fragment for a negative composition offset
([ADR 0308](0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md)). The search went through all
top-level boxes to the end of the file, also in a file without fragments. A few bytes after the last box that are no
box themselves refused the file, although every picture was there
([issue 1124](https://github.com/martinfrancois/seizurecheck/issues/1124)). Without an edit list the same bytes
changed nothing. Such bytes exist: [ExifTool's history](https://exiftool.org/ancient_history.html) names an "unknown
trailer" of MOV and MP4 videos in versions 12.81, 12.82 and 12.96.

The same search refused some cut files. In a file whose movie box comes first, a cut in or before a picture is found
by the index, which places a frame beyond the end of the file. A cut in the sound after the last picture leaves every
picture in the file. FFmpeg reads the video to its end. The size of the `mdat` box shows the cut, and so does the
index of the sound, which seizurecheck does not check. The search found the size in a file with an edit list. A file
without one got a verdict.

Which bytes at the end of a file without fragments show that it is cut?

## Decision Drivers

* A finished file from a common tool gets a verdict, and a cut file gets none where a simple check finds the cut
  ([ADR 0317](0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md)).
* An edit list says nothing about the end of the file, so it must not change the answer.
* A fragment that seizurecheck passes over must be one that FFmpeg passes over too.

## Considered Options

* Refuse only an `mdat` box that does not fit
* Check the index of every track instead of the size of the box
* Pass over every malformed box
* Refuse every malformed box, with an edit list or without one

## Decision Outcome

Chosen option: "Refuse only an `mdat` box that does not fit", because it is the one box whose size tells a cut from
bytes that a tool added.

This holds for a file whose movie box has no `mvex` box and which has no `moof` box after it:

* The first malformed top-level box ends the search for fragments. FFmpeg 9.0.3 stops there too: at a size below that
  of the header, and a size past the end of the file takes it to the end (`mov_read_default` in `libavformat/mov.c`).
* An `mdat` box after the movie box whose size does not fit in the file makes the file damaged, once FFmpeg has
  read it to its end. The message gives the byte of the box, its size and the bytes that are left.

In a fragmented file every malformed top-level box still counts as damage
([ADR 0236](0236-fragmented-mp4-box-sizes-show-cuts.md)), because a fragment can be lost there without another sign. A
file with a `moof` box after its movie box counts as fragmented also without an `mvex` box. FFmpeg needs the `trex` box
inside `mvex` to read a fragment, and it takes one from any other box it reads as well.
[ADR 0735](0735-a-cut-file-with-boxes-seizurecheck-cannot-read-does-not-open.md) says how the search for a negative
composition offset goes on behind a malformed box.

### Consequences

* Good, because a complete file with a trailer gets the same verdict with an edit list as without one.
* Good, because a file cut in its sound is refused without an edit list too, as a fragmented one is.
* Bad, because a file whose `mdat` box states a wrong size past the end of the file loses its verdict, also where every
  picture is there. Copying the streams into a new file with FFmpeg writes a right size.
* Bad, because an `mdat` box of size 0 runs to the end of the file wherever that is, so a cut in the sound inside one
  still goes unseen.
* Neutral, because a cut inside another box after the media data, such as `free`, is not named. It takes no
  picture or sound away.
* Neutral, because the analysis versions stay: no picture or time of a file that had a verdict changes
  ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)).

### Confirmation

`a_malformed_top_level_box_ends_the_search_for_fragments_without_a_trex_box` and
`a_file_without_fragments_falls_short_only_of_the_size_of_its_mdat_box` in `crates/seizurecheck-decode/src/mp4.rs`
test the two rules. In `crates/seizurecheck-decode/tests/decode/`, `edit_lists.rs` decodes files with bytes after the
last box, `stated_length.rs` files cut in the sound, and `refusals.rs` files cut before and in a picture. Run
`cargo test --locked -p seizurecheck-decode`.

## Pros and Cons of the Options

### Refuse only an `mdat` box that does not fit

The boxes after the movie box are read by their sizes, and only the type `mdat` counts.

* Good, because text, zeros and other data of a tool cost no verdict.
* Bad, because the headers of the boxes after the movie box are read once more.

### Check the index of every track instead of the size of the box

The check that finds a cut in a picture would look at the sound and all other tracks too.

* Good, because it also finds a cut in an `mdat` box of size 0, and a wrong size of the box would cost no verdict.
* Bad, because a track of a MOV file can keep its samples in another file. FFmpeg builds the index of such a track too,
  and its offsets say nothing about where this file ends, so a complete file could be refused.

### Pass over every malformed box

The search for fragments ends at the first malformed box, and nothing else is checked.

* Good, because it is the smallest change.
* Bad, because a file with an edit list that is cut in its sound would then get a verdict.

### Refuse every malformed box, with an edit list or without one

The rule for fragmented files would hold for all files.

* Good, because one rule covers every file.
* Bad, because complete files with a trailer, which have a verdict without an edit list today, would lose it.
