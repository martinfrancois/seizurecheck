## Context

`ff_generate_avci_extradata` in FFmpeg's `libavformat/demux_utils.c` holds six configurations, each
a sequence and a picture parameter set of an AVC-Intra class. The MXF reader calls it for every
H.264 stream whose descriptor holds no configuration, and the MOV reader for an AVC-Intra sample
entry without one. FFmpeg's H.264 decoder copies the colours of a set to its context only when a
slice activates the set through its picture parameter set (`h264_init_ps` in
`libavcodec/h264_slice.c`), and a picture parameter set keeps the sequence parameter set it was
read with.

## Goals / Non-Goals

**Goals:** a verdict for a stream that replaces the made-up sets before its first slice, with the
colours of its own sets; the same refusals as before for sets that truly differ.

**Non-Goals:** deciding whether a stream without sets of its own should be read at the full range
the made-up set states; a verdict for a stream whose own sets differ.

## Decisions

- The reader of H.264 parameter sets knows the six made-up sequence parameter sets by their
  SHA3-256 digests, taken from the header byte to the last byte that is not zero, so the same
  set is found behind start codes with FFmpeg's padding and inside a configuration record.
- Only the configuration the stream starts with is looked at this way. A set that a packet or a
  later configuration brings counts when it is read.
- A made-up set keeps its colour description with what the slice reader stores for the set. A
  picture parameter set copies that when it is read, as FFmpeg's keeps its set, and the first
  slice that names such a picture parameter set hands the description to the comparison.
- FFmpeg skips a unit whose header byte has its top bit set, where the reader takes it by its
  type, and behind a length FFmpeg reads a unit of its own after the bytes 0, 0, 1 inside a
  unit, which the reader does not see. After such a unit the reader cannot tell which sets
  FFmpeg holds. Every made-up set of the first configuration then counts at once, replaced or
  not. The same descriptions count as before this change, later and in another order.

## Risks / Trade-offs

A digest tells the bytes of a set and not who wrote it. A file whose own first configuration
holds one of the six strings of bytes is read like one FFmpeg made the set up for: the set counts
only if a slice uses it, so such a file is no longer refused where the packets replace the set
with one that describes the colours in another way. FFmpeg tags no frame from a set no slice
uses.
