## Approach

Use the phase of decoding to distinguish a missing final NUT index from a failed seek.
In FFmpeg 9.0.3, `find_and_decode_index` in `libavformat/nutdec.c` calls `find_duration`
when the final index marker is missing. That path logs the timestamp error when it
cannot find a sync point. A later seek uses the same timestamp reader.

Keep the decoder's existing classifications, exact file offsets and raw messages. Prefer
the existing evidence of a cut inside a specific AVI chunk or MXF item to general advice
about a damaged packet.
