# Design

## Context

ADR 0174 holds back an MPEG packet that ends in a sequence end code after a slice, in
`SequenceEnds` and `HeldPackets` in `crates/seizurecheck-decode/src/stuffing.rs`, which read every
packet of an MPEG-1 or MPEG-2 video stream. Other codes went to FFmpeg unchecked. The check of
each frame against the first, in `video_file.rs`, sees a change of size, pixel format or colour
tags, but FFmpeg's frames show nothing of the settings it carries from one sequence to the next.

## Goals / Non-Goals

- Goal: no verdict where FFmpeg would decode a sequence with settings of another, wherever the
  code stands and with no code at all.
- Goal: a stream that ends in a code FFmpeg reads past keeps its verdict.
- Non-goal: a group of pictures that lost its I picture (issue 107, first shape).
- Non-goal: zero stuffing in MPEG-2 (issue 98).

## Decisions

- `SequenceEnds::read` gives `Err(Misread)` for a packet that is itself refused, and the held
  packet's `Ending` carries it, so the refusal comes in order with the packets before it.
- A code with bytes after it in its packet, or more than one code, refuses that packet. A packet
  that ends in a code not right after a slice waits like a code of ADR 0174: the next packet
  refuses it, the end of the stream sends it whole.
- `Parameters::kept_by` compares each sequence header's values but the matrix flags and matrices,
  the presence of the sequence extension right after it, and every sequence-level extension
  with the stream's. The code check comes first, so a sequence after a code in the same packet is
  refused for the code.
- A packet after the first must start with a start code, after any zero bytes, and hold no slice
  or picture extension before its first picture header; no packet may end right after a sequence
  header or in `00 00 01`. Only the first packet may start with other bytes, as nothing comes
  before it. This check comes before the others, and a packet that ends after a sequence header
  is refused by it rather than by the comparison of parameters.
- `HeldPackets::mpeg1` and `mpeg2` take the stream's decoder configuration, and `SequenceEnds`
  reads it as the stream's first sequence, as FFmpeg does before the first packet. A
  configuration with anything but sequence headers, their extensions, group headers and user
  data, or with the TMPGEnc mark, refuses the file at the first packet.
- A packet with more than one picture is refused, unless they are a top and a bottom field of one
  frame.
- The TMPGEnc mark `\0TMPGEXS\0` at one of the first 20 positions after a user data start code
  refuses the file. FFmpeg reads user data on to the end of the packet, start codes included,
  and looks there when more than 29 bytes follow; seizurecheck looks however many follow.
- The check whether an extension belongs to a sequence is `sequence_extension_id`, used wherever
  extensions are told apart.
- The bytes of a header or extension end before the zero bytes before the next start code, and a
  sequence header's values read those bytes as zero, so stuffing changes no comparison.
- `KeptEndCode` becomes `Misread`, since two of its reasons are no longer about a code that stays.
- The tests of the check of each frame against the first move to H.264 joins, as the MPEG-2 joins
  are now refused at their second sequence header.
- `generate.sh` writes the two Matroska fixtures itself: FFmpeg's parser ends a packet after each
  code, and the ffmpeg program drops a packet before the first key frame.

## Risks / Trade-offs

- [Matroska files with the code at the start of a packet or alone in one, before a sequence with
  the same parameters, are refused] → no muxer that keeps FFmpeg's packets writes them.
- [A code with zero bytes after it in the last packet is refused] → no fixture or clip has it.
- [A Matroska, MP4 or AVI file whose packets are not cut where a picture, group or sequence
  starts is refused] → muxers store one picture per packet.
- [A change of size, chroma format or colour description in MPEG-2 is refused with a message that
  does not name it] → the file gets no verdict either way.
