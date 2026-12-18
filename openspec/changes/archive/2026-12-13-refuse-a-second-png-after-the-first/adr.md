# Decision review

## Does this change make a lasting decision?

Yes. Refusing a second PNG in a `png_pipe` file, and leaving APNG files unchanged, is a lasting interpretation that a reader could not recover from the code alone.

## Decision records of this change

- Added docs/adr/0412-a-png-file-that-holds-a-second-png-after-the-first-is-refused.md: a PNG file that holds a second PNG after the first is refused, with the byte where the second PNG starts

## Records in force that this change relies on

- docs/adr/0313-an-animated-png-longer-than-ffmpeg-s-probe-before-its-first-frame-is-read-as-an-animation.md: an animated PNG that does not fit FFmpeg's first probe is opened with the APNG reader, which this change does not alter
