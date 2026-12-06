# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added docs/adr/0191-an-error-about-a-stream-seizurecheck-does-not-analyse-does-not-end-the-decoding.md:
  the messages of FFmpeg's own decoders for audio, subtitle and attached streams do not end the
  decoding, and the decoder leaves out the packets of every other stream once the video is
  picked. FFmpeg looks at the file as before. It narrows ADR 0080.

## Records in force that this change relies on

- docs/adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md
- docs/adr/0082-the-video-stream-is-the-one-ffmpeg-picks.md
- docs/adr/0160-a-verdict-judges-the-pictures-and-viewer-warnings-stay-out-of-the-report.md
