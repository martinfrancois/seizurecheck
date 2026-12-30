---
status: accepted
date: 2026-12-30
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A cut file with boxes seizurecheck cannot read does not open

## Context and Problem Statement

seizurecheck reads some boxes of an MP4 or MOV file itself: the edit list, the sample table, the count of sample
descriptions, and the colours and ICC profile of the track. Where it could not read one, it refused the file, unless the
container showed that the file is cut. Then it went on as if the box were not there, and named the cut once every frame
was read.

A run with `--to` can end before that, because damage after the range takes no verdict away
([ADR 0317](0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md)). In a cut file with an edit list that
seizurecheck could not read, such a run measured other pictures than players show in the range. A video that flashes
in its first second got six passes for that second
([issue 1246](https://github.com/martinfrancois/seizurecheck/issues/1246)).

What does seizurecheck do with a cut file when it cannot read one of these boxes?

## Decision Drivers

* A time range is measured on the pictures the file shows in it, in their colours, or gets no verdict.
* Damage after a time range takes no verdict away.
* The message says what is wrong with the file.

## Considered Options

* Refuse the file when it opens
* Refuse it only for a time range
* Refuse it only for the edit list

## Decision Outcome

Chosen option: "Refuse the file when it opens", because these boxes hold for every frame, wherever the cut is, and a cut
file gets no verdict on the whole of it anyway.

The error is damage. Its message names the box that cannot be read and then the cut. Where both are the same box, it is
named once.

The search of a cut fragmented file for a negative composition offset
([ADR 0308](0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md)) needs a rule of its own, because the cut
itself is a box that does not fit. The search goes on there: every `moof` box from the start of that box to the end of
the file is searched as well, and one that cannot be read refuses the file.

When FFmpeg 9.0.3 opens a file that ends in a cut `moof` box, it reads the `trun` boxes before the cut. A negative
offset in them moves the times of all frames, also of those in earlier fragments (`mov_read_trun` and `mov_read_packet`
in `libavformat/mov.c`). Mostly such a file is refused anyway, because the pictures of the cut fragment lie past the end
of the file, but a fragment can also place its pictures before itself. An index of the fragments (`sidx`) takes FFmpeg
to fragments behind a box with a wrong size. A cut inside an `mdat` box has no `moof` box behind it, so the range before
it keeps its verdict. Without a `trex` box FFmpeg reads no sample of any fragment (`mov_read_tfhd` and `mov_read_trun`).
So where no `trex` box lies behind the start of the box that does not fit, nor before it outside media data, the search
ends at that box.

A file whose movie box lacks the track FFmpeg reads the video from is refused as well, whole or cut. A `moov` box that
states too small a size leaves the track outside it. FFmpeg then reads the track as a box of its own, and seizurecheck
found no edit list and went on without one. Only the picture of a still HEIF or AVIF image has no track: such a file
holds it in a `meta` box, and FFmpeg gives it one index entry and a time base of 1 s.

### Consequences

* Good, because a time range of a cut file is measured with the edit list, the colours and the sample table of the
  file, or not at all.
* Good, because the message names both faults of the file.
* Bad, because a cut file with a box seizurecheck cannot read loses the verdict for a range before the cut also where
  that box would have changed nothing. An example is a movie box that states a size past the end of the file, without
  an edit list.
* Bad, because a fragmented file with an edit list that is cut in the first bytes of a `moof` box, before what it
  holds on the video, or in one that holds only sound, loses it too, although no offset of the video is left to read
  there.
* Bad, because a whole file whose movie box states a wrong size and lacks the track is refused also without an edit list.
* Neutral, because bytes in the media data behind the cut's start that spell `moof` by chance refuse such a file as
  well.
* Neutral, because the analysis versions stay: no picture or time of a file that keeps its verdict changes
  ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)).

### Confirmation

In `crates/seizurecheck-decode/tests/decode/edit_lists.rs`, two tests decode cut files with and without fragments
whose edit list can and cannot be read.
`a_time_range_before_a_cut_gets_a_verdict_only_with_an_edit_list_that_can_be_read` in
`crates/seizurecheck-cli/tests/time_range.rs` runs the command on them with `--to`.
`a_fragment_behind_a_malformed_box_of_a_fragmented_file_counts` in `crates/seizurecheck-decode/src/mp4.rs` tests the
search. Run `cargo test --locked -p seizurecheck-decode` and
`cargo test --locked -p seizurecheck-cli --test time_range`.

## Pros and Cons of the Options

### Refuse the file when it opens

Every error in reading the boxes stops the opening, with the cut in the message where the container shows one.

* Good, because one rule covers all boxes and all runs.
* Bad, because frames before the cut are no longer decoded, although nothing uses them.

### Refuse it only for a time range

A check of the whole file would decode up to the cut and name it then, as before.

* Good, because the check of the whole file does not change.
* Bad, because the decoder does not know of the range, and the check of the whole file ends without a verdict either
  way.

### Refuse it only for the edit list

The other boxes would still be passed over.

* Good, because a cut file with a broken sample table keeps the verdict for a range before the cut.
* Bad, because the colours of the pictures could still be wrong in the range.
