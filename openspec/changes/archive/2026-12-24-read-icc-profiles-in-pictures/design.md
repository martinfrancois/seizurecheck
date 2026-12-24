# Design

## Context

FFmpeg hands on the profile of a JPEG and of a TIFF picture and passes over that of a JPEG 2000 picture. The rule for a
profile in the track of an MP4 or MOV file exists.

## Goals / Non-Goals

Every place in the pictures where a real file can hold a profile. The colour space numbers of JPEG 2000 are not a goal.

## Decisions

- `picture_profiles.rs` holds the profile of each picture against the first one.
- `mjpeg.rs` finds the segments with a part of a profile, so that a part FFmpeg misses, a second profile and a field
  without one are noticed.
- `jpeg2000.rs` takes the profile from the colour specification box, and `mp4.rs` uses it for the `jp2h` box of each
  sample entry and for the `glbl` box, a copy of it. `ffi/mod.rs` uses it for the header of the stream, to which FFmpeg
  copies that box.

ADR 0621 has the options and the reasons.

## Risks / Trade-offs

A video with a profile that is not recognised gets no verdict, also where players pass over the profile.
