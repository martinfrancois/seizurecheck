# Design

## Context

`HeldPackets` in `stuffing.rs` reads every packet of an MPEG video stream with `Syntax` before
FFmpeg gets it, and holds packets back until `Shown` has decided their zero bytes. A packet
outside the set ends the decoding. The first packet of a cut recording is outside the set, and
so is its last.

## Goals / Non-Goals

- Goal: a capture cut at both ends gets a verdict on its whole pictures.
- Goal: every frame analysed is the frame the whole stream gives for the same picture.
- Goal: the report names what was left out.
- Goal: damage inside a stream still gets no verdict, and decoding is not measurably slower.
- Non-goal: a cut that seizurecheck cannot tell from damage without reading macroblocks, and field
  pictures. Each has an issue.

## Decisions

- `HeldPackets` leaves packets out itself, so the decoder seizurecheck opens never gets them. While
  no packet was accepted, it keeps a copy of `Syntax` from before a packet without a sequence
  header and restores it when the packet is refused for a reason
  `Outside::starts_inside_a_sequence` names. It then skips to the next packet that holds a
  sequence header and reads it as the first. The first refusal is kept and given at the end of
  the stream when no packet holds a sequence header.
- A packet that holds a sequence header is never left out. FFmpeg reads every packet while it
  opens the file and takes the decoder configuration, the frame rate and the colours from the
  first sequence header, so that header has to be the one the stream is read from.
- A packet before the first sequence header that holds a sequence extension or a sequence
  display extension is refused and not left out. FFmpeg takes the frame delay, the frame rate
  and the colours from those two extensions without a sequence header before them too.
- `open_input` opens the container in two steps and notes which streams have a decoder
  configuration before FFmpeg reads ahead. For the others FFmpeg makes the configuration from
  the first packet with a sequence header. `Syntax` reads it as before, and `HeldPackets` leaves
  out a packet before that one also when it would read as a start with that configuration.
- The last packet waits when `Syntax` refuses it for a last row without a slice and it holds no
  sequence end code. The next packet makes it damage. The end of the stream drops it.
- `Shown::end_stream` accepts the zero bytes of the stream's last packet without the proof and
  marks the packet, so that it is not counted as stuffing. `Shown::end` keeps the proof for a
  sequence end code. `Shown::end_inside_a_picture` reads what `Syntax` kept of the headers of a
  last picture that is left out, so that zero bytes before it are decided by that picture.
- `PacketFacts` says with `ForwardReference` whether a B picture has its forward reference, has
  it on the word of `closed_gop`, or lacks it, in place of one flag.
- The log sink marks a message of a decoder context that seizurecheck did not open as read-ahead.
  `check_the_opening` drops the waiting messages when all are read-ahead and the first packet
  starts inside a sequence.

## Risks / Trade-offs

- A player may show what seizurecheck leaves out. The interpretations and
  `docs/what-a-pass-does-not-cover.md` say so.
- Zeros in place of the last picture of a stream now get a verdict, on the pictures before it.
- The packets before the first sequence header are left out even when an I picture comes
  earlier, because the file does not hold the quantiser matrices that picture was coded with.
