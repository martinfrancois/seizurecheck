## Context

ISO/IEC 14496-12:2015, clause 8.6.6, lets an edit start and end inside the time of a sample. FFmpeg
9.0.2 drops a frame whose composition time lies before an edit's media time
(`mov_fix_index` in `libavformat/mov.c`). GStreamer, Firefox and WebKit show the rest of that frame;
FFmpeg and Chromium leave it out. ADR 0308 has the measurements of each form.

## Goals / Non-Goals

**Goals:** analyse the frames of an MP4 or MOV video track at the times and for the durations its
edit list gives them, and give no verdict where players differ in ways that one analysis cannot
cover.

**Non-Goals:** the edit lists of other tracks, such as a longer audio track, and edit lists of
containers other than the MP4 family.

## Decisions

- FFmpeg's `ignore_editlist` makes it return every frame at its composition time. `mp4::edit_list`
  reads the `elst` box of the track whose `tkhd` holds the stream's number, with the movie and
  media timescales.
- `edit_list::Edits::of` checks the list and turns it into media ranges with presentation starts.
  `edit_list::EditedFrames` takes the frames in presentation order and gives back the frames to
  show: a frame before an edit waits for the next one, which tells whether the edit starts inside
  it. The source keeps a queue, since one frame from FFmpeg can release two.
- A frame shown in part, and the first frame of every edit, carry a mark that makes the frame slot
  grid start again.
- A box seizurecheck cannot read is refused as not read, except where the stated-length check has
  already found the file short, which refuses it as damaged once every frame is read.

## Risks / Trade-offs

A frame at the end of an edit is analysed only for the part the edit shows, while every player
keeps the last frame on screen after the video ends. Files with forms that players show
differently lose their verdict; none of the real-footage files has one.
