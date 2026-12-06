---
status: accepted
date: 2026-11-30
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois]
---

# seizurecheck applies the edit list of an MP4 video track itself

## Context and Problem Statement

An MP4 or MOV track can carry an edit list (`elst`), which maps stretches of the track's media
onto the presentation: each edit names where in the media it starts, how long it lasts and the
rate the media plays at, and an edit that starts at the media time -1 shows nothing for its
duration. ISO/IEC 14496-12:2015, clause 8.6.6, defines the box. A note there says that an edit
need not start or end on the time of a sample: a player that enters an edit inside a sample shows
that sample for the part of its duration that lies inside the edit, and the last sample of an
edit may likewise be cut short.

FFmpeg 9.0.2, which seizurecheck links, applies an edit list by the time each frame starts
(`mov_fix_index` in `libavformat/mov.c`). A frame whose composition time lies before the edit's
media time is marked to be discarded and is never returned, whatever its duration, and the frames
after it start at 0. A frame that an edit enters partway is therefore not analysed at all, and
every frame after it starts that much earlier than a player shows it
([issue 331](https://github.com/martinfrancois/seizurecheck/issues/331)). FFmpeg also returns the last
frame of an edit with its whole duration, ignores the rate, and applies no edit list to a
fragmented file.

What players show was measured on files of 64 by 32 pixels at 10 frames per second whose frame n
has the luma 16 + 20n, encoded with FFmpeg 8.1.3 (VP9, H.264 with and without B-frames, negative
composition offsets, variable frame durations, fragmented files) and given edit lists written by
hand. The players were GStreamer 1.28.3 (`qtdemux`, `decodebin`, the sink's clipping rules) and
Firefox, Chromium and WebKit as Playwright 1.63 ships them, read by seeking in steps of 10 ms and
reading the luma from a canvas. Chromium uses FFmpeg's reader for MP4. Times are in milliseconds
of the presentation; Fn is frame n.

| Edit list | GStreamer, Firefox, WebKit | FFmpeg, Chromium |
| --- | --- | --- |
| One edit from 250 ms, inside F2 | F2 from 0 to 50, F3 from 50 | F3 from 0, F2 left out |
| The same with B-frames, or with frames of 50 and 150 ms | GStreamer, and Firefox and WebKit where measured: the rest of the entered frame | FFmpeg: the entered frame left out |
| The same with negative composition offsets | GStreamer: the rest of the entered frame | FFmpeg: the entered frame from 0 for its whole duration, every later frame 50 ms later |
| One edit on a frame boundary | the same in every player | the same in every player |
| One edit that ends inside F5 | F5 until the edit ends | F5 for its whole duration |
| Two edits, the second from inside F7 | GStreamer and WebKit show F7 from 200 to 250; Firefox shows the first edit only | F7 left out, F8 follows the first edit |
| Second edit starting inside the frame the first one ends in | GStreamer shows that frame twice; WebKit once | the frame once, then the next one |
| An empty edit of 150 ms before the media | GStreamer shows nothing for 150 ms; WebKit shows the first frame for it; Firefox misreads its length | FFmpeg starts the first frame at 150 |
| An empty edit between two edits | GStreamer shows nothing; WebKit leaves it out | FFmpeg returns F0 in it; Chromium shows F0 for 10 ms |
| Rate 0 (a dwell), rate -1 | every player plays the media forward at rate 1; GStreamer reads -1 as 65,535 | rate ignored |
| A last edit of no length | GStreamer and Firefox play to the end of the media; WebKit shows nothing | nothing, or no edit in a fragmented file |
| Fragmented file, one edit from inside F2 | GStreamer and Firefox as for one edit | no edit applied: every frame, some before 0 |
| Audio longer than the video's edit | Firefox goes on showing video frames after the video's edit ends; GStreamer and WebKit stop | the video stops at the edit's end |

How should seizurecheck time the frames of a track with an edit list, and which forms should get no
verdict?

## Decision Drivers

* seizurecheck analyses the pictures a player shows, for as long as it shows them
  ([what a pass does not cover](../what-a-pass-does-not-cover.md)).
* Where players differ, the analysis must cover what each of them shows, or give no verdict.
* A file whose edits start on frame boundaries, which is nearly every MP4 file, must keep its
  frames, times and verdicts.
* No mechanism of its own for a case another one already covers.

## Considered Options

* Apply the edit list in seizurecheck, with FFmpeg's reader told to ignore it
* Recover the frame FFmpeg discards, and keep FFmpeg's edit list handling
* Refuse every file whose edit list starts or ends inside a frame
* Keep FFmpeg's handling

## Decision Outcome

Chosen option: "Apply the edit list in seizurecheck, with FFmpeg's reader told to ignore it",
because it gives every frame the time the standard's note and three of four players give it, and
the view of FFmpeg and Chromium is contained in it for every form seizurecheck accepts.

seizurecheck opens MP4 and MOV files with FFmpeg's `ignore_editlist` option, so FFmpeg returns every
frame at its composition time, and reads the edit list of the selected track itself: the track
whose `tkhd` box holds the number FFmpeg gives the stream, with the timescales of the movie and
the media. A frame is shown wherever the stretch of media from its composition time to the next
frame's lies inside an edit:

* A frame that the first edit enters partway is shown from the edit's start until the next frame,
  for the rest of its time. This is the frame of issue 331.
* A frame that an edit ends inside is shown until the edit ends. So is the last frame of an edit
  that states a shorter duration, when a frame of the media follows it: a player shows each
  frame until the next one starts. The last frame of the media is shown for its own duration, as
  without an edit list.
* Empty edits before the first edit that shows media delay the frames. The report counts its
  times from the first frame, so the delay changes nothing in it.
* A last edit of no length runs to the end of the media, as GStreamer and Firefox play it.
* Frames after the last edit are left out.
* Durations are turned into media ticks rounded to the nearest tick, as FFmpeg rounds them. Where
  the media timescale is coarser than the movie's, a frame that an edit shows for less than half
  a media tick is not analysed; seizurecheck times nothing more finely than a tick of the media.
* The first frame of each edit, and the frame after one shown in part, start the grid of
  [ADR 0206](0206-frame-slots-that-hold-no-frame-are-named-in-the-report.md) again, so an edit
  boundary is no empty frame slot.

The same holds for the edit list of an AVIF image sequence, whose repeat flag seizurecheck leaves to
its own loop of animated images.

These forms get no verdict, with a message that names them, because the players' views are not
contained one in another:

* an edit after the first that starts inside the time a frame is shown for, found as the frames
  are read: between the start of a frame and the start of the next, or inside the duration of the
  last frame, and with a last frame whose duration is unknown any later edit after its start;
  FFmpeg shows a direct change from the last frame of the edit before to the first whole frame
  of this one, which no other player shows;
* frames that FFmpeg returns out of the order of their times where one of the two lies outside
  an edit or in another edit than the other, before the frame that ended a frame shown in part,
  or as the last frame of an edit that ends before the next frame, because the edit then shows
  another picture than the one whose time it holds, or for a time seizurecheck's clock decides;
  inside one edit such frames are left to seizurecheck's clock, as without an edit list, and after
  the end of the last edit they change nothing;
* a fragmented file whose fragments give a sample of the video track a negative composition
  offset. FFmpeg reads every offset as a signed number and moves the times of the fragments'
  samples later by the largest negative offset it has read so far (`mov_read_trun` in
  `libavformat/mov.c`), with or without `ignore_editlist`, so the times it returns are not the
  composition times the edit list counts in, and the amount can grow from one fragment to the
  next. A file without fragments is not moved: FFmpeg moves its decoding times earlier instead;
* an empty edit after an edit that shows media;
* a rate other than 1, a dwell included, which every player plays at rate 1 against the box;
* edits whose media goes back or overlaps the edit before, and an edit of no length before the
  last;
* a repeat flag outside an AVIF image sequence;
* a media timescale other than FFmpeg's time base for the stream, a frame without a time, or a
  last frame before an edit without a duration;
* an edit list box seizurecheck cannot read in one way: a version other than 0 or 1 of it or of the
  `tkhd`, `mvhd` or `mdhd` box, a count that does not match its size, two lists or two tracks
  with the stream's number, or a compressed movie header (`cmov`), which FFmpeg inflates and
  seizurecheck does not.

A stream that no `trak` box holds, such as the image item of a still HEIF or AVIF file, which
FFmpeg numbers by its item, has no edit list.

FFmpeg and Chromium leave out a frame that the first edit enters partway and start the next one
at 0; with negative composition offsets FFmpeg shows that frame for its whole duration instead.
Either way every transition in FFmpeg's view is in seizurecheck's view too, at the same distance
from the others, so a failure there is a failure here; seizurecheck's view can hold one transition
more, the one out of the frame FFmpeg leaves out. This other reading is recorded here and not
applied.

### Consequences

* Good, because a flash in the frame an edit enters partway is counted. On the fixture
  `edit-list-starting-and-ending-inside-a-frame.mp4` the white frame 0 makes 7 transitions in one
  second, a failure of ITU-R BT.1702-3; FFmpeg's reading gives 6 and a pass.
* Good, because a fragmented file follows its edit list, which FFmpeg ignored, where its
  fragments give no sample a negative composition offset.
* Good, because files whose edits start on frame boundaries keep their frames, times and digests:
  every decoder fixture and every real-footage file with an edit list does.
* Bad, because files with a later edit inside a frame, a dwell, or an empty edit between edits
  lose their verdict, and so do fragmented files with an edit list whose fragments give a sample
  a negative composition offset, as FFmpeg's writer gives them with `negative_cts_offsets`. None
  of the 29 real-footage files has one.
* Bad, because a frame at the end of an edit is analysed for the part the edit shows, which a
  player that holds the last frame after the end shows for longer. The report's duration ends
  where the edit ends.
* Neutral, because Firefox goes on showing video frames past the end of the video track's edit
  while a longer audio track plays. seizurecheck analyses the frames inside the edit, as the other
  players show them; the limits page names the case.
* Neutral, because FFmpeg no longer marks a frame of an MP4 file as discarded for an edit list:
  it returns every frame, and seizurecheck leaves out those before the start of an edit by their
  times. The check of ADR 0299 on B pictures that FFmpeg decodes with a grey frame in place of the
  picture before their group takes them as they come and reads no discard mark, so the edit list
  alone decides which of them are shown. Its three MP4 fixtures keep their results: 11 frames for
  `mpeg2-edit-list-starting-at-a-b-picture-after-its-i-picture.mp4`, 6 frames and a verdict for
  `mpeg2-edit-list-hiding-b-pictures-predicting-backward-in-a-closed-group.mp4`, and damage at
  byte 1075 for `damaged-edit-list-hiding-b-pictures-predicting-forward-in-a-closed-group.mp4`.

Every rule set's analysis version goes up by one, because a frame that FFmpeg left out is now
analysed.

### Confirmation

The unit tests in `crates/seizurecheck-decode/src/edit_list.rs` and `mp4.rs` cover each form of the
table and each refusal. `crates/seizurecheck-decode/tests/decode/edit_lists.rs` decodes the five
fixtures of the section "Edit lists that start or end inside a frame" of
`crates/seizurecheck-decode/tests/fixtures/generate.sh`, and
`a_flash_in_a_frame_an_edit_list_shows_in_part_is_counted` in
`crates/seizurecheck-cli/tests/reports.rs` checks the failure. The pinned digests of every other
fixture stay as they were. Run `cargo test --locked -p seizurecheck-decode` and
`cargo test --locked -p seizurecheck-cli --test reports`.

## Pros and Cons of the Options

### Apply the edit list in seizurecheck, with FFmpeg's reader told to ignore it

FFmpeg returns every frame at its composition time, and seizurecheck works out which frames each edit
shows and for how long.

* Good, because every frame gets the time the edit list gives it, at both ends of every edit.
* Good, because it covers fragmented files and AVIF image sequences with the same code.
* Bad, because seizurecheck reads the `moov` box once more, next to FFmpeg.

### Recover the frame FFmpeg discards, and keep FFmpeg's edit list handling

The discarded packet would be decoded and returned, with a time worked out from the edit list.

* Good, because FFmpeg's timestamps stay as they are for every other frame.
* Bad, because the time of the recovered frame needs the same reading of the edit list, and FFmpeg
  has already moved every other frame by the time it cut off.
* Bad, because it leaves the end of an edit, fragmented files and later edits as FFmpeg reads
  them.
* Bad, because FFmpeg's discard mark also marks the B-pictures that an edit hides after the key
  frame they are decoded from, so one mark would carry two meanings.

### Refuse every file whose edit list starts or ends inside a frame

Such a file would get no verdict, and the others would keep FFmpeg's handling.

* Good, because it needs no timing of its own.
* Bad, because files that every player shows the same way, up to the frame FFmpeg leaves out, lose
  their verdict.

### Keep FFmpeg's handling

seizurecheck would analyse the frames FFmpeg returns, at the times it gives them.

* Good, because nothing changes.
* Bad, because a frame that players show is not analysed, and the frames after it are analysed
  earlier than they are shown, without a note.

## More Information

The measured files, the scripts that wrote their edit lists and the logs of the players are
scratch files and are not in the repository; the fixtures reproduce the forms seizurecheck keeps or
refuses. The 15 MP4, MOV and AVIF files among the real footage that have an edit list each start
it at the composition time of their first frame, and none ends it inside a frame.
