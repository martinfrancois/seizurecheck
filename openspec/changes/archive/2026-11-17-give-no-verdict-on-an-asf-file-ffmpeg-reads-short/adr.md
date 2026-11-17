# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added docs/adr/0230-an-asf-file-whose-packets-hold-more-frames-than-ffmpeg-reads-gets-no-verdict.md:
  an ASF file whose data packets hold more frames of the video than FFmpeg reads gets no verdict,
  and FFmpeg's `asf_o` reader is not taken.

## Records in force that this change relies on

- docs/adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md
- docs/adr/0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md
