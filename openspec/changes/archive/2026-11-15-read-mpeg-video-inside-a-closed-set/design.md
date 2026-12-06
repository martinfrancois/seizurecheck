# Design

## Context

`stuffing.rs` read the packets of an MPEG-1 or MPEG-2 video stream in three places: for the
stuffing rule of ADR 0172, for the end codes of ADR 0174, and for the refusals of ADR 0185
(`SequenceEnds`, `Parameters`). Each looked for the start codes it knew and passed the rest.
`DecodeError::Damaged` carried every refusal.

## Goals / Non-Goals

- Goal: no verdict for a stream unless seizurecheck has read all of it down to the slice starts and
  found it inside a stated set.
- Goal: the ordinary files keep their verdicts, and decoding is not measurably slower.
- Goal: a refusal says whether the file is damaged or its layout is not read.
- Non-goal: reading macroblocks.
- Non-goal: a stuffing proof for MPEG-2 (issue 98) and field pictures (issue 104).
- Non-goal: other codecs.

## Decisions

- One parser, `Syntax` in the new module `mpeg_video.rs`, reads a packet once from its first start
  code to its last and gives `PacketFacts` or an `Outside` reason. It holds the state FFmpeg
  holds between packets: the stream's first sequence header, the last one, the last group's
  `closed_gop` and `broken_link`, and how many I and P pictures came.
- `Outside` is one enum with one sentence for each reason. `Outside::damaged` names the three
  that are damage. `ffi/mod.rs` turns the others into `DecodeError::NotRead`.
- `HeldPackets` in `stuffing.rs` keeps its job, the stuffing proof and the end codes, on
  `PacketFacts`. `Groups::read` no longer parses bytes.
- A packet whose zero bytes are not shown to be stuffing is refused by seizurecheck when its group is
  decided, in the order of the packets, so the refusal names the right packet.
- When FFmpeg fails to open a stream, the decoder reads the first packet with `Syntax` and
  reports its reason when it has one. A stream that starts before its first sequence header
  then gets seizurecheck's sentence, not FFmpeg's "Invalid frame dimensions".
- `explode` is set through the decoder options for the two codec ids only (`is_mpeg_video`), so
  no other decoder changes.
- The parser's tests write streams field by field with the `testing` module, so each row of the
  set has a test that does not depend on an encoder.

## Risks / Trade-offs

- The set follows FFmpeg 9.0.2. A new FFmpeg that reads another start code or extension needs a
  look at the set. The fixtures that FFmpeg decodes without an error pin today's behaviour.
- Legal streams outside the set lose their verdict. ADR 0186 lists them.
- The `closed_gop` flag is taken at its word, with an interpretation in every verdict.
