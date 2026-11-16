# Design

## Context

`h264_init_ps` in FFmpeg's `libavcodec/h264_slice.c` sets the transfer function at the first
slice of every picture from the last alternative transfer characteristics message, and nothing
clears that message. With one decoder thread (ADR 0200) every frame after a message gets its
transfer function. See proposal.md.

## Goals / Non-Goals

- Goal: x264's HLG streams, with the message on key frames, get a verdict.
- Goal: no frame gets the transfer function of another coded video sequence's message.
- Non-goal: reading streams whose messages name two transfer functions.

## Decisions

- `Transfers` loses its scope: H.264 and HEVC both need the message at every picture that starts
  a coded video sequence, and at every picture before the first message.
- In H.264 an IDR picture starts a coded video sequence. The reader holds a picture at its first
  slice, the one whose `first_mb_in_slice` is 0.
- A message of an unspecified or unknown transfer function counts as a transfer function of its
  own, in H.264 and HEVC: FFmpeg keeps it as the last message, and the frames after it do not get
  what it says. In H.264 they get the set's transfer function at every picture where the set
  states one (`h264_init_ps`); in HEVC the set's, or unspecified, wherever a set comes into use
  (`hevc_frame_start`); otherwise the one before.
- Pictures before the first message get an error of their own, since they need not form a coded
  video sequence, as in a stream cut inside one.

## Risks / Trade-offs

- [The rule rests on one decoder thread] → ADR 0201 says so, and that H.264 needs the rule of
  every packet again if frame threads come back.
