## Why

FFmpeg's MP4 reader applies an edit list by the time each frame starts. A frame that an edit
enters partway is never returned, so seizurecheck did not analyse it, and every frame after it was
analysed that much earlier than players show it. A flash in that frame went uncounted
([issue 331](https://github.com/martinfrancois/seizurecheck/issues/331)). FFmpeg also shows the last
frame of an edit for its whole duration, ignores the rate of an edit, and applies no edit list to
a fragmented file.

## What Changes

- MP4 and MOV files are opened with FFmpeg's `ignore_editlist` option, and seizurecheck applies the
  edit list of the video track to the frames itself.
- A frame that the first edit enters partway is analysed for the rest of its time, and a frame
  that an edit ends inside until the edit ends. Fragmented files follow their edit list too.
- A later edit that starts inside a frame, an empty edit after an edit that shows media, a rate
  other than 1, edits that go back or overlap, a repeat flag outside an AVIF image sequence and an
  edit list seizurecheck cannot read in one way get no verdict.
- The first frame of each edit starts the grid of empty frame slots again.
- Every rule set's analysis version goes up by one, and the real-footage results are recorded
  again.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: the frames of an MP4 or MOV video track are timed by its edit list as seizurecheck reads
  it.

## Impact

`crates/seizurecheck-decode/src/edit_list.rs` (new), `mp4.rs`, `ffi/mod.rs`, `frame_slots.rs` and
`video_file.rs`; four decoder fixtures; a test of the command; the analysis versions of all six
rule sets; the real-footage results; ADR 0308 and the limits page. Files whose edits start on
frame boundaries keep their frames and times: every pinned fixture digest stays.
