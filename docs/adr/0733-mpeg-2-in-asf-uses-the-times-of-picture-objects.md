---
status: accepted
date: 2026-12-30
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers]
---

# MPEG-2 in ASF uses the times of picture objects

## Context and Problem Statement

The complete file in [issue 1159](https://github.com/martinfrancois/seizurecheck/issues/1159)
holds 50 pictures. The first three objects give times of 3,100, 3,140 and 3,180 ms. The file
states a preroll of 3,100 ms. With FFmpeg 9.0.3 the decoder gave the frames times of 0, 80
and 120 ms. It estimated the last time at 2,000 ms and reported an empty slot at 40 ms.
Which times should the analysis use?

## Decision Drivers

* An object can span packets or hold only zero stuffing.
* A missing picture must still leave its slot empty.
* B pictures can follow a P picture in the file and precede it on screen.

## Considered Options

* Take the increasing object times in display order
* Give each frame one period of the frame rate
* Give each coded picture its object's time

## Decision Outcome

Chosen option: "Take the increasing object times in display order", because the file gives
the intervals between frames even where the decoder delays a picture.

The count of [ADR 0243](0243-count-coded-pictures-in-asf-media-objects.md) already assembles
complete objects of the selected stream. Keep the first fragment's time only for an object
that holds a picture. Subtract the preroll. The B picture fixture stores I P B B P B B P B
with times rising from 0 to 320 ms in steps of 40 ms. The first B picture takes the second
time on screen. Giving it its own object's time would put it at 80 ms and the P picture
that follows it on screen at 40 ms.

Keep FFmpeg's timing for the whole stream if the count is unavailable, a picture lacks a
time, the times fail to rise or the table would exceed the 16 MiB bound used for an object.
The count can still detect omitted pictures when only the times are unavailable.

Keep it too where the order of the file doesn't show which frame a time belongs to. The times belong
to the order of the file. The frames can come in another one, or fewer of them, in two cases. B
pictures are shown before the picture ahead of them. In a cut out of a longer recording, FFmpeg leaves
out B pictures that predict from a picture before the cut, and seizurecheck leaves out the packets
before the first sequence header
([ADR 0198](0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md)).
Even steps give the right intervals all the same. Steps that differ by more than the 1 ms of rounding
put a gap at the wrong frame. So use uneven times only if the stream starts with an I picture after a
sequence header and holds no B picture.

Two cuts made by FFmpeg show both sides. Each holds 12 pictures, of which 10 are shown. With steps of
40 ms, the frames now step by 40 ms, where FFmpeg shows the first one for 160 ms. With times of 0, 1,
2, 20 and 60 ms and so on, the first four frames would start within 20 ms, and the file would get a
verdict on them. FFmpeg starts them at 0, 60, 100 and 140 ms and gives the last frame no time, so the
file gets no verdict.

FFmpeg takes a time from a payload extension over the ordinary one. This reading doesn't follow the
extensions, so a file that has any keeps FFmpeg's timing.

A file can also store the two fields of a frame as two pictures with a time each. With the codec tag
`DVR `, FFmpeg joins them, so 20 pictures 20 ms apart become 10 frames 40 ms apart. The table would start
those frames 20 ms apart. A video that holds such a picture keeps FFmpeg's timing.

### Consequences

* Good, because the three complete files end at 2,000 ms and a gap remains visible.
* Bad, because keeping the times costs four bytes per picture up to the bound. Files outside
  this reading can still get the extra period, such as one with B pictures and a gap or one that
  stores the two fields of a frame as two pictures.
* Neutral, because the intervals between pictures can change a verdict under any rule set.
  Each analysis version rises under [ADR 0032](0032-tool-version-and-analysis-version-per-standard.md).

### Confirmation

Run `cargo test --locked -p seizurecheck-decode --test decode -- mpeg_2_in_asf frame_slots asf_frames`.
The tests check the times, the one missing picture at 200 ms, both cuts and the refusal when FFmpeg
leaves out pictures.

## Pros and Cons of the Options

### Take the increasing object times in display order

Pair the times of complete picture objects with the frames as the decoder shows them.

* Good, because a header object takes no slot and a split object takes one.
* Bad, because the table needs a bound.

### Give each frame one period of the frame rate

Start at zero and count frames at the stated rate.

* Good, because this needs only a counter.
* Bad, because it fills the real gap at 200 ms and discards any start offset.

### Give each coded picture its object's time

Carry each time with the picture through reordering.

* Good, because this follows the picture when there are no B pictures.
* Bad, because the times in the B picture fixture would go backwards.
