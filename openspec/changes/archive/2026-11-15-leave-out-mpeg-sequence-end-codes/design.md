# Design

## Context

`decode_chunks` in FFmpeg's `libavcodec/mpeg12dec.c` gives each slice the rest of the packet as
its data, and `mpeg_decode_slice` counts the bits left in it at the end of the last row. The
parser of MPEG video ends a packet right after a sequence end code, so the code's 32 bits are
counted, and with `bitstream` more than 8 bits left is an error. See proposal.md.

## Goals / Non-Goals

- Goal: a stream that ends a sequence with the code, as both standards ask, decodes to the
  pictures it has.
- Goal: damage near the code, and a new sequence whose pictures depend on what came before the
  code, still refuse the file.
- Non-goal: zero stuffing in MPEG-2 (issue 98).
- Non-goal: a code that does not end a packet after a slice: after user data or a
  `sequence_error_code`, at the start of a packet or alone in one. FFmpeg reads past it as
  before; issue 112 is the next change.

## Decisions

- `SequenceEnds` in `stuffing.rs` finds a packet that ends in the code after a slice and decides
  it from the packets after it: the next must start with a sequence header, every sequence
  header in it must repeat the last one before the code, read from its start it must have set
  the same sequence-level extensions as were last set before the code, wherever they stood, by
  each of its pictures and by its end, its first picture must be an I picture of a whole frame,
  and the picture after it, in the same packet or the next, no B picture. The end of the stream
  decides for the code. Any other decision names its reason, `KeptEndCode`, and the decoder
  refuses the file with it.
- `HeldPackets` holds such a packet, and every packet after it, until the decision, as it holds
  MPEG-1 packets with stuffing until their group ends. A packet is sent shortened only when
  everything at its end is decided for: the code and, in MPEG-1, the stuffing before it.
- The decoder turns the bytes it leaves out into zero bytes after making the packet writable, so
  FFmpeg reads the same padding after the data as for any other packet.
- `HeldPackets::release` says whether stuffing was among the bytes left out, so that only stuffing
  counts in the `zero-stuffing-left-out` note.
- With the same parameters, FFmpeg reads the new sequence as a repeated sequence header, which
  gives the pictures of a fresh start. A drain and `avcodec_flush_buffers` at the code were
  tried and dropped: the flush keeps `low_delay`, the colour description and the coding of
  coefficients of the sequence before.

## Risks / Trade-offs

- [A new sequence after the code with a B picture right after its first I picture is refused,
  in a closed group too] → in an open group the B picture predicts from before the code, and
  a group marked closed in error cannot be told from a closed one; ADR 0174 says why.
- [A join of sequences with other parameters is refused] → FFmpeg would read the new sequence
  with fields of the one before.
- [Zero stuffing between the code and the next sequence header is refused] → no fixture or clip
  has it.
- [A new sequence whose first I picture is coded as two fields is refused] → a Matroska or AVI
  file may store the fields in two packets, and the decoder does not follow fields to the
  picture after the frame; MPEG-2 field pictures in elementary, program and transport streams
  get no verdict anyway (#104).
