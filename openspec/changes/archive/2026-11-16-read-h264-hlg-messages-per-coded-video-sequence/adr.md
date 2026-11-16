# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added docs/adr/0201-every-coded-video-sequence-carries-the-alternative-transfer-message-and-an-unspecified-one-counts.md:
  a part of an H.264 stream is a coded video sequence, as for HEVC, and a message of an
  unspecified or unknown transfer function counts in both codecs. It narrows ADR 0197.

## Records in force that this change relies on

- docs/adr/0197-a-stream-gets-a-verdict-on-its-alternative-transfer-function-only-where-every-part-carries-it.md
- docs/adr/0200-the-decoder-runs-on-one-thread.md
