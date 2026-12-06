# Refuse inconsistent FLV tag bounds

## Why

[Issue 250](https://github.com/martinfrancois/seizurecheck/issues/250) replaces the final video
tag without changing the file size. FFmpeg 9.0.2 ends decoding after two of three frames
without an error. Both GStreamer and FFmpeg files then receive a verdict on that prefix.
The metadata size alone does not detect the overwrite.

## What changes

Read FLV tag boundaries independently of FFmpeg, checking that every tag and its following
previous-tag size fit the file and agree. Refuse an inconsistent file through the existing
length-check path. Retain ADR 0234's narrowly scoped metadata error exception.

## Capabilities

### Modified capabilities

- `decoding`: reject malformed FLV tag chains, including same-length final-tag damage.

## Impact

Decoder structure checks, public decoder and CLI regressions, generated damage fixtures,
ADR 0251 and coverage documentation. No codec parser, container demuxer or analysis rule
changes. Files with coherent tag structure still depend on FFmpeg for payload validation.
