---
status: accepted
date: 2026-11-18
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers]
---

# Count coded pictures in ASF media objects

## Context and Problem Statement

[Issue 243](https://github.com/martinfrancois/seizurecheck/issues/243) reports an ASF file of H.264
video that passes after FFmpeg silently leaves out frames. ADR 0230 counts complete media
objects, but excludes H.264, HEVC, MPEG-4 Part 2 and MPEG-2 because objects without pictures
are not necessarily packets FFmpeg hands on.

The fixture encoder, FFmpeg 8.1.3, wrote 50 black frames of each codec at 64 by 32 and 25 frames
per second. Increasing the last packet's stated padding by 1,200 bytes leaves its payloads
intact. The pinned decoder, FFmpeg 9.0.2, hands on 15 H.264 pictures, 15 HEVC pictures,
7 MPEG-4 pictures and 28 MPEG-2 pictures without an error. The command exits 0 on each file.
The packet offsets come from these files' headers, not the offsets in the issue.

How should the ASF completeness check cover these codecs without counting headers as pictures?

## Decision Drivers

* A verdict must not silently leave out pictures that the file holds.
* Separate headers, multiple slices and audio objects must not inflate the video count.
* Input sizes must not cause unbounded allocation.
* The change must reuse the ASF payload reading and existing codec helpers.

## Considered Options

* Count picture starts in complete media objects
* Count every media object for all four codecs
* Decode the skipped ASF payloads independently

## Decision Outcome

Chosen option: "Count picture starts in complete media objects", because it detects the
reproduced losses without assuming that a header-only object is a picture.

The existing ASF packet walker still follows the selected stream and the payload lengths,
independently of overstated padding in a packet with several payloads. For the four codecs,
it assembles one complete media object at a time, checking the object number, size and
consecutive fragment offsets. A recording's initial fragment without its beginning and its
unfinished final object add no pictures, as under ADR 0230.

H.264 uses the existing Annex B splitter and Exp-Golomb reader to identify slices whose
`first_mb_in_slice` is zero. HEVC uses Annex B units and `first_slice_segment_in_pic_flag` in
the base layer. MPEG-4 Part 2 uses the VOP start code, and MPEG-2 uses the picture start code.
Other slices, parameter sets, delimiters, user data and MPEG-2 zero stuffing add no pictures.
The same reading counts pictures in the packets FFmpeg hands on, so a header-only packet
cannot compensate for a missing picture. Other codecs keep the original media-object and
packet comparison.

This is a bounded subset, not a second complete codec parser. Both packet size and media-object
size are limited to 16 MiB. No count is available if packet fields cannot be followed, fragment
offsets disagree, an object exceeds the bound, or an object or returned packet contains more
than one picture start. H.264 partitioned, auxiliary and extension slices and HEVC non-base
layers also give no count. Length-prefixed units and picture headers split between media
objects are outside this Annex B reading. These limitations remain in
`docs/what-a-pass-does-not-cover.md`. More than one first slice is excluded because it can
represent distinct pictures or redundant representations of the same picture.

The check runs at the existing end-of-packets boundary, after the container's stated-length
check and before flushing the decoder. It preserves the not-read message with held and read
counts. MPEG-2 has one delayed picture there, so its regression yields 27 frames before the
error naming 28 read pictures. No expected duration is inferred and no analysis rule changes.

### Consequences

* Good, because all four reproduced silent losses give no verdict.
* Good, because header-only objects and multiple slices do not inflate the count.
* Bad, because unsupported layouts still have no independent completeness count.
* Bad, because one sequential read of the file and up to one packet and one object in memory
  are needed for the count.

### Confirmation

Run `ci/run cargo test --locked -p seizurecheck-decode --test decode asf_frames`. The generated
50-frame regressions assert not-read errors with 50 held pictures and the read counts above,
and 15, 15, 7 and 27 frames yielded. Valid controls cover complete files, objects spanning
200-byte packets, header-only objects, MPEG-2 zero objects, multiple slices and audio before
video. The complete decoder suite checks every fixture against its pinned digest.

## Pros and Cons of the Options

### Count picture starts in complete media objects

Read the selected stream's payload fragments and count supported coded-picture starts.
Compare them with the same count in FFmpeg's packets.

* Good, because it uses the encoded pictures as evidence and ignores header-only objects.
* Bad, because supported syntax and memory bounds leave documented cases without a count.

### Count every media object for all four codecs

Remove the codec exclusion and compare the raw media-object count with FFmpeg's packet count.

* Good, because it adds almost no code.
* Bad, because valid objects containing only headers or zero stuffing inflate the count.

### Decode the skipped ASF payloads independently

Reassemble all objects and feed FFmpeg directly instead of using its ASF demuxer.

* Good, because all pictures could then be analysed.
* Bad, because timestamps, parser configuration and packet delivery become a second demuxer
  implementation, beyond this completeness fix.
