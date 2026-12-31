---
status: accepted
date: 2026-12-31
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The shift FFmpeg adds to a part of the frame times is taken out

## Context and Problem Statement

A fragmented MP4 file can give a picture a negative composition offset. FFmpeg 9.0.3 then moves the times of the track
later, so that no picture is shown before it is decoded. It adds the largest negative offset it has read so far
(`mov_read_trun` and `mov_finalize_packet` in `libavformat/mov.c`), at the moment it returns a packet. Two things make
that amount differ within a video:

* **An index.** With a `sidx` box whose parts end where the file does, or where its random access index (`mfra`) starts,
  FFmpeg reads a fragment only when it gets there. Where a later fragment has a larger negative offset, all pictures from
  there on come later than those before.
* **A sample table before the fragments.** Where the `moov` box itself holds pictures with negative offsets, FFmpeg
  starts their decoding times that much earlier (`mov_build_index`), which undoes the shift for them. The pictures of the
  fragments keep it, with an index or without one.

seizurecheck then measured a flash sequence across that place over a longer time than the file states. A file that
FFmpeg wrote with `-movflags +cmaf+global_sidx+frag_keyframe` passed all six rule sets. The same pictures without
fragments failed five of them ([issue 1251](https://github.com/martinfrancois/seizurecheck/issues/1251)). With main at
version 1.0.1, files of 150 frames that hold the same flashes gave:

| File | Largest negative offset, in frames | Passes | Length |
| --- | --- | --- | --- |
| No fragments; fragments without an index; equal offsets in all fragments | | 1 of 6 | 6.00 s |
| Index of all fragments | 0, then 2 | 6 of 6 | 6.08 s |
| Index of all fragments | 0, 1, then 2 | 6 of 6 | 6.08 s |
| Index of all fragments | 1, then 2 | 6 of 6 | 6.04 s |
| Index before each fragment, as `-movflags +dash+negative_cts_offsets` writes | 0, then 2 | 6 of 6 | 6.08 s |
| Sample table, then fragments with an index | 0, then 2 | 6 of 6 | 6.08 s |
| Sample table, then fragments with an index or without one | 2, then 2 | 6 of 6 | 6.08 s |
| The same with an edit list | 2, then 0 | 6 of 6 | 6.08 s |

What does seizurecheck do with such a file?

## Decision Drivers

* A frame's time is the time the file states ([ADR 0077](0077-frame-times-are-exact-also-when-the-container-rounds-them.md)).
* A valid file that FFmpeg itself writes gets a verdict.
* A time that is not certain gets no verdict, never a pass.
* A file whose pictures all move by one amount keeps its frames, times and verdicts.

## Considered Options

* Take the difference out of each packet's time, by the boxes of the file
* Refuse such a file
* Let FFmpeg read all fragments before the first packet
* Change FFmpeg's reader with a patch

## Decision Outcome

Chosen option: "Take the difference out of each packet's time, by the boxes of the file", because the composition time
of a picture is stated in the file, and with it the exact amount FFmpeg added to this packet.

When the file opens, seizurecheck reads the offsets of the video track from every `moof` box and works out whether FFmpeg
can move its pictures by amounts that differ. If not, it changes nothing. If so, it finds the picture of each packet by
the byte where the file holds it, and compares the packet's time with the composition time the boxes give. The
difference is FFmpeg's shift for this packet. What it has over the least shift of the track is taken out: that of the
first fragment with pictures of the track, or 0 where a sample table holds the first pictures. So the first frame keeps the
time it had, and the later ones follow at the distances the file states.

FFmpeg 9.0.3 with the patches of the pinned build, none of which changes `mov.c`, shows why no rule about the fragment of a
packet is needed:

* A packet returned before the next fragment is read keeps the old shift. The packets FFmpeg reads ahead while it opens
  the file have the shift of that moment.
* All pictures of the new fragment have the new shift, also those shown before pictures that come earlier in the file.
* A packet's duration comes from the boxes and has no shift in it. The last frame ends at the right time once it starts
  there.
* After a seek for `--from` or a replay, FFmpeg can return a packet of an early fragment with the shift of a late one.
  The lookup by byte does not depend on what FFmpeg has read. The seek itself lands at the wanted picture or before
  it, because FFmpeg takes its shift out of the target first.

An edit list changes none of this. seizurecheck applies the list itself and opens the file with FFmpeg's option
`ignore_editlist`, with which FFmpeg does not read the list (`mov_read_elst`), so its packet times are those of the
same file without one. In a file with a sample table the least shift is 0, so the corrected times are the media times the
edits refer to. They also hold for an edit list that starts later than 0, one with an empty edit and one with several edits.

A file whose offsets grow gets no verdict where damage hides the time or the place of a picture, where two runs of the
track lie at the same bytes, where no picture of the boxes starts at the packet's byte, or where the difference is not
between the least and the largest shift. The error names the cause.

The same holds where FFmpeg marks a picture to be left out (`AV_PKT_FLAG_DISCARD`). With `ignore_editlist`, only fragments
that overlap in decoding time cause the mark (`mov_read_trun`). FFmpeg's decoder then drops the picture without an error.
After a mark of the Anevia packager this happens to files whose own times do not overlap. FFmpeg takes the time of each
fragment from the random access index there, less its shift at that moment. A fragment after one with a larger negative
offset then starts too early for FFmpeg. The uncorrected times could step back at that place, which ended the check. The
corrected ones do not, so the mark is checked itself.

Whether the offsets grow has to be known first. In a file whose fragments FFmpeg reads late, or whose sample table has a
negative offset, damage of these kinds, which can hide an offset or the track it belongs to, is therefore an error in any
case:

* a `moof` box that does not fit in the file or states a size smaller than its header
* boxes in a `moof` or `traf` box that do not fit in it
* a `trex` or `tfhd` box too short for its fields

This also holds with a time range that ends before the damage, as for the other boxes seizurecheck cannot read
([ADR 0735](0735-a-cut-file-with-boxes-seizurecheck-cannot-read-does-not-open.md)).

A wrong size that still fits can hide an offset without any of these signs. Examples are an `mdat` or `moov` box of size 0,
which then runs to the end of the file, and a `moof`, `traf` or `mvex` box that ends right after its header. FFmpeg can
still find the fragments, and the file can pass with the times moved, as before this decision.
[What a pass does not cover](../what-a-pass-does-not-cover.md) names this limit. Such a file is damaged, and refusing these
sizes could cost valid files their verdict, so it is left to an issue of its own.

All other damage counts only once an offset has grown. A fragment without a decoding time (`tfdt`) behind a sample table,
for example, keeps its verdict where the offsets do not grow. FFmpeg refuses some boxes before it reads an offset in them,
and leaves the rest of the `moof` box unread. seizurecheck does the same when it looks for the largest offset.

### Consequences

* Good, because these files get the verdicts, frame times and length of the same pictures without fragments, also with
  `--from` and `--to`.
* Good, because the check of each packet does not rest on when FFmpeg reads a fragment. An FFmpeg version that does so at
  another moment gives the same times or an error.
* Good, because a file with an index gets no verdict with `--to` any more where the header of a `moof` box in the range is
  damaged and FFmpeg skips that fragment
  ([issue 1252](https://github.com/martinfrancois/seizurecheck/issues/1252)).
* Bad, because seizurecheck reads the fragments of such a file a second time, and holds one entry for each `trun` box.
* Bad, because the same damage behind the range also takes the verdict away, which that issue wants to keep.
* Bad, because damaged boxes in a fragment can end in an error where FFmpeg would have gone on with fewer pictures. This
  holds for every file with an index of all its fragments or negative offsets in its sample table where the damage hides
  an offset, and for a file whose offsets grow with any damage to the boxes the times need.
* Neutral, because an edit list on a file with a negative offset in a fragment still gets no verdict
  ([ADR 0308](0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md)).
* Neutral, because the analysis version of every rule set goes up by one, since frame times can change each verdict
  ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)).

### Confirmation

`crates/seizurecheck-decode/tests/decode/growing_offsets.rs` compares the time of every frame of each kind of file with
the literal times, and seeks to both sides of the jump. Four of the files have an edit list.
`a_fragmented_file_gets_the_verdicts_and_times_of_the_file_without_fragments` in
`crates/seizurecheck-cli/tests/time_range.rs` compares the reports, whole and with time ranges.
`a_file_whose_fragments_overlap_for_ffmpeg_gets_no_verdict` covers the pictures FFmpeg leaves out. The tests in
`crates/seizurecheck-decode/src/mp4/fragment_times.rs` cover crafted boxes. Run
`cargo test --locked -p seizurecheck-decode` and `cargo test --locked -p seizurecheck-cli --test time_range`.

## Pros and Cons of the Options

### Take the difference out of each packet's time, by the boxes of the file

seizurecheck reads the `tfhd`, `tfdt` and `trun` boxes, and the sample table where it holds pictures.

* Good, because it covers reordered pictures, seeks and files with several tracks with one rule.
* Bad, because it is a second reader of these boxes, which must follow FFmpeg's rules for base offsets and defaults.

### Refuse such a file

Opening would end without a verdict where the largest negative offset grows in an indexed file, or a sample table has one.

* Good, because it needs only the largest offset of each fragment.
* Bad, because files that FFmpeg writes with documented options would get no verdict, and nothing is wrong with them.

### Let FFmpeg read all fragments before the first packet

A seek to the end and back would make FFmpeg read the last fragment first, so the shift would not grow any more.

* Good, because it needs no reader of its own.
* Bad, because a seek reads one fragment and not those between, so the largest offset can stay unread.
* Bad, because a sample table before the fragments still gives two shifts.

### Change FFmpeg's reader with a patch

The pinned FFmpeg build would add one shift to every packet.

* Good, because the times would be right where they are made.
* Bad, because FFmpeg would have to read all fragments when it opens the file, which the index is there to avoid.
* Bad, because every update of FFmpeg would have to carry the patch along.

## More Information

FFmpeg also takes a `sidx` box that lies inside another box, and goes by the `mfra` box after a `free` box with a mark of
the Anevia packager. No tool is known to write the first. seizurecheck counts such a file as one whose fragments are read
late, without working out whether FFmpeg does so. The lookup of each packet does not depend on that. The time FFmpeg takes
from the `mfra` box does make its fragments overlap, though, and such a file gets no verdict.

Looking up every packet of every fragmented file would need no search for an index. It would also end a damaged file
without an index in an error, where seizurecheck now gives a verdict on the pictures FFmpeg returns. That question
belongs to [issue 1250](https://github.com/martinfrancois/seizurecheck/issues/1250).

Look at this again when an FFmpeg update changes `dts_shift` in `libavformat/mov.c`.
