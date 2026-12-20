## Context

FFmpeg's H.264 decoder shows no picture before a recovery point and its HEVC decoder skips the
leading pictures of a clean random access picture, but both log errors for the pictures before
the first parameter sets, and the H.264 decoder logs errors when a picture after a recovery point
names a reference picture from before it. Each error ends the decoding.

## Goals

Analyse what a decoder that follows the standard shows of such a recording, and nothing it would
show differently. Keep every other error, and the frame-number check, after the start.

## Decisions

Read each packet's units before FFmpeg gets it. Find the first picture, and whether decoding can
start at it with the parameter sets the decoder holds in the form the stream means. Doubt a set
that only a configuration with start codes carried, which FFmpeg may have made from packets further
on, and one that a packet left out changed, and refuse a later picture that names one. Leave out
every packet from the first picture up to the first that can start, and keep the AVI index, the edit list and the field pass
in step with what is left out. Forgive only the read-ahead errors about a missing picture
parameter set at the opening. Forgive the H.264 reference messages only on one thread,
with FFmpeg's slice and memory management traces in order, and only for a picture not decoded
since the start. Stop forgiving at an IDR picture, at an operation that marks every picture
unused, after 16 changes of the frame number, once the reference frames since the start fill what
the stream keeps, at a gap in the frame numbers, or at a field without its other field.

## Risks

FFmpeg's trace is read by its words; another wording leaves the messages unforgiven and refuses
the file again, which the fixtures show. An I picture without a recovery point message is no
start, so such a stream stays refused unless it holds another start.
