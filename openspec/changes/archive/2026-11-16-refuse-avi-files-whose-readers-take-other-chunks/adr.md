# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added docs/adr/0221-an-avi-file-gets-a-verdict-only-where-its-indexes-agree-with-ffmpeg.md:
  an AVI file gets no verdict where VLC leaves out a stream before the video, where its two
  indexes list different chunks of the video, where the index VLC goes by lists other chunks than
  FFmpeg's, gives a chunk another length than it stores or lists none of the video, where VLC
  reading on past that index finds a chunk of the video, where the chunks of the video in the
  order they are stored are not those of that index, or where FFmpeg reads a chunk its index does
  not list, whatever the codec. It narrows ADR 0213.

## Records in force that this change relies on

- docs/adr/0015-four-step-procedure-for-interpretations.md
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md
- docs/adr/0169-a-frame-time-that-does-not-rise-takes-its-decoding-time-one-frame-on.md
- docs/adr/0193-a-pass-names-its-limits-on-one-page-that-a-test-ties-to-the-code.md
- docs/adr/0213-mpeg-1-video-in-an-avi-file-shows-each-frame-one-frame-period-after-the-one-before.md
