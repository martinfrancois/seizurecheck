# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added docs/adr/0196-frames-of-other-codecs-get-a-verdict-only-where-their-headers-describe-the-colours-alike.md:
  an AV1, MPEG-4 Part 2 or PNG stream whose headers describe the colours differently is not
  read, and the other codecs seizurecheck has files of take each frame's colours from its own
  header. It narrows ADR 0075.

## Records in force that this change relies on

- docs/adr/0192-a-stream-whose-parameter-sets-describe-the-colours-differently-is-not-read.md
- docs/adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md
- docs/adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md
