## Context

FFmpeg's readers of Matroska, MP4 and MPEG transport streams put the base layer stream and the
enhancement layer stream of a Dolby Vision video into a stream group of the type
`AV_STREAM_GROUP_PARAMS_DOLBY_VISION` and name the enhancement layer in it (`el_index`). The
Matroska reader does not go by `bl_present_flag` for this, since tracks in real files state it as
1 for an enhancement layer.

## Goals / Non-Goals

**Goals:** no verdict on the pictures of an enhancement layer that FFmpeg pairs with a base
layer; the same verdict as before for the other track of a pair and for a track FFmpeg pairs
with none.

**Non-Goals:** a pairing of seizurecheck's own for tracks FFmpeg leaves apart; picking the base
layer track in place of the track FFmpeg picks.

## Decisions

- The check runs when the file opens, on the stream that was picked, right after the check of
  the configuration record. It asks whether a Dolby Vision group names that stream as its
  enhancement layer.
- The refusal is the existing error for a layout seizurecheck does not read.
- seizurecheck keeps analysing the track FFmpeg picks. Where that is the enhancement layer, the
  file gets no verdict, as a file whose enhancement layer says it holds no base layer does.

## Risks / Trade-offs

An enhancement layer track that says it holds a base layer and that FFmpeg does not pair is
still read like a base layer when FFmpeg picks it, and a track that holds both layers beside
exactly one other HEVC track in Matroska is refused when it is picked. ADR 0343 names both.
