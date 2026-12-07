## Context

FFmpeg's readers of MP4, Matroska and MPEG transport streams hand the Dolby Vision configuration
of a stream on as side data of the kind `AV_PKT_DATA_DOVI_CONF`, a record of single bytes
(`AVDOVIDecoderConfigurationRecord` in `libavutil/dovi_meta.h`).

## Goals / Non-Goals

**Goals:** no verdict for a video whose pictures need Dolby Vision processing to be shown, with
a message that says so; the same verdict as before for a base layer a player shows.

**Non-Goals:** measuring the picture a Dolby Vision player makes; finding Dolby Vision metadata
in a stream whose container states no configuration.

## Decisions

- The check runs when the file opens, on the stream that was picked, before the decoder is set
  up. It reads the profile and the compatibility by their place in the record.
- The refusal is the existing error for a layout seizurecheck does not read, so the command and
  the report need no change.
- A record too short for the compatibility is refused, since a missing number must not read as a
  compatible base layer.
- Profile 5 with a compatibility other than 0 is refused as a contradiction, so that one flipped
  bit in the field does not give a profile 5 file a verdict.

## Risks / Trade-offs

A profile 5 stream without a configuration in its container, such as a bare HEVC stream, is still
read as a file without colour tags. The limits page says so.
