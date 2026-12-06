# Design

## Approach

- `open_decoder` sets `codec::Flags::UNALIGNED` on every decoder context, together with
  `LOW_DELAY` for VVC. In FFmpeg 9.0.2 only `apply_cropping` in `libavcodec/decode.c` reads the
  flag, and passes `AV_FRAME_CROP_UNALIGNED` to `av_frame_apply_cropping`.
- seizurecheck reads the planes through their row strides, so planes that start at any byte need no
  other change.

## Why not crop in seizurecheck

It would repeat `av_frame_apply_cropping` with its checks. ADR 0212 compares the options.
