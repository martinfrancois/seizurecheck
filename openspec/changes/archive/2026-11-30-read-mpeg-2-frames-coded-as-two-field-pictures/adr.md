## Decision review

[ADR 0307](../../../../docs/adr/0307-a-frame-coded-as-two-field-pictures-is-read-when-one-packet-holds-both.md)
records why a frame of two field pictures is read when one packet holds both, what the second
field picture has to agree with, why the linked FFmpeg follows the macroblocks of each field
picture, which field picture streams stay refused, and the measurements against FFmpeg, libmpeg2
and the MPEG reference decoder. It narrows ADR 0186.
