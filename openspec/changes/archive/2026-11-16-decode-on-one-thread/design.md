# Design

## Context

`ff_thread_receive_frame` in FFmpeg's `libavcodec/pthread_frame.c` keeps one packet in decoding
per thread and hands frames back in order. seizurecheck reads FFmpeg's log after each call, so a
line that a thread logs while it decodes a later packet lands at a call that depends on timing.
See proposal.md.

## Goals / Non-Goals

- Goal: the same outcome in every run and on any number of processors.
- Goal: a whole check of an ordinary file takes no longer.
- Non-goal: a faster decoder. The analysis sets the speed today.

## Decisions

- `open_decoder` asks FFmpeg for one thread, with no thread type. FFmpeg hands the same count to
  dav1d.
- The bit-exact flags and the plain inverse transform of ADR 0083 stay.
- The VVC decoder gets low delay as well: it keeps one frame in decoding per processor whatever
  the thread count (`vvc_decode_init` in `libavcodec/vvc/dec.c`), and low delay keeps one.
- A Theora header among the packets of the frames is refused as not read: on one thread FFmpeg
  reads it and can keep the colour tags of the header before (`vp3_decode_frame` in
  `libavcodec/vp3.c`).

## Risks / Trade-offs

- [Decoding alone takes 1.8 to 4.4 times as long] → measured on three real clips, the whole check
  took within 4% of its time with frame threads. ADR 0200 has the numbers.
