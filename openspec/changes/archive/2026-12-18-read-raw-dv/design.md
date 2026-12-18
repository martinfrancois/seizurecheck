# Design

## Context

`CONTAINERS` in `crates/seizurecheck-decode/src/ffi/mod.rs` is the list FFmpeg's
`format_whitelist` gets. ADR 0079 adds a name with a fixture, a row in
`every_container_on_the_list_is_read` and a look at whether the reader opens other files.

## Goals / Non-Goals

**Goals:**

- Read raw DV.
- Show that the three common DV formats decode from each container they come in.

**Non-Goals:**

- Read the field timing of DV. The field model still reads only the codecs it names.
- Add RealMedia, GXF or AV1 in its Annex B form.

## Decisions

- `dv` joins the list. In FFmpeg 9.0.3, `libavformat/dv.c` reads only from the file it was given:
  it calls neither `io_open` nor `avio_open`, and none of the project's FFmpeg patches touch it.
- The fixtures scale the 64 by 32 test picture up to the sizes DV allows, because the DV encoder
  takes no other size. Each holds one frame, because a DV frame is 144,000 bytes and more.

## Risks / Trade-offs

- The seven fixtures add about 2 MB to a checkout, 200 kB compressed in the repository.
