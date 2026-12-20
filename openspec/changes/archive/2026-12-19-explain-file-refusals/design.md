## Approach

Use the phase of decoding to distinguish a missing final NUT index from a failed seek.
In FFmpeg 9.0.3, `find_and_decode_index` in `libavformat/nutdec.c` calls `find_duration`
when the final index marker is missing. That path logs the timestamp error when it
cannot find a sync point. A later seek uses the same timestamp reader.

Keep the file offsets and raw messages. A NUT timestamp diagnostic before the first
picture and before the reader has a packet position identifies the opening check.
Format the explanation there so that callers still receive the original diagnostic
in `DecodeError::Damaged`.

Use `DecodeError::OpenStep` for failures while reading stream details, reading codec
settings or starting the decoder. The operation and the raw diagnostic need separate
fields. Adding a field to `Open` would break callers that construct it or match it
exhaustively. The error enum already allows new variants.

Prefer the existing evidence of a cut inside a specific AVI chunk or MXF item to general advice
about a damaged packet.
