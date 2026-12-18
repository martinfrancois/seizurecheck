# Design

## Context

`CONTAINERS` in `crates/seizurecheck-decode/src/ffi/mod.rs` is the list FFmpeg's
`format_whitelist` gets. ADR 0079 adds a name with a fixture, a row in
`every_container_on_the_list_is_read` and a look at whether the reader opens other files.

## Goals / Non-Goals

**Goals:**

- Read raw DV.
- Show that DV25 PAL decodes from raw DV, MOV and AVI, and DVCPRO50 and DVCPRO HD 1080 from MOV
  and AVI.
- Note that a raw DV file states no length, as an elementary stream does.

**Non-Goals:**

- Read the field timing of DV. The field model still reads only the codecs it names.
- Add RealMedia, GXF or AV1 in its Annex B form.

## Decisions

- `dv` joins the list. In FFmpeg 9.0.3, `libavformat/dv.c` reads only from the file it was given:
  it calls neither `io_open` nor `avio_open`, and none of the project's FFmpeg patches touch it.
- The fixtures scale the 64 by 32 test picture up to the sizes DV allows, because the DV encoder
  takes no other size. Each holds one frame, because a PAL DV25 frame is 144,000 bytes and the
  others are larger.
- `dv` joins `LENGTH_UNSTATED`. A raw DV file is a run of frames without a header that states how
  many there are, so a file cut at a frame boundary reads as a complete, shorter video, as
  [ADR 0217](../../../../docs/adr/0217-a-cut-at-a-frame-boundary-of-a-stream-that-states-no-length-is-named.md)
  says of elementary streams.

## Risks / Trade-offs

- The seven fixtures add about 2 MB to a checkout, 200 kB compressed in the repository.
