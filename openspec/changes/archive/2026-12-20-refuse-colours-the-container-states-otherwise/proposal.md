## Why

An MP4 file whose `colr` box states the BT.709 transfer function over an H.264 stream that states
sRGB was measured with the stream's sRGB curve and nothing said so
([issue 788](https://github.com/martinfrancois/seizurecheck/issues/788)). A player that follows the
box shows other light levels. Inside one stream, ADR 0192 and ADR 0196 already refuse colours
described two ways; between the container and the stream nothing was compared.

## What changes

The decoder reads the colour tags the container states before FFmpeg reads into the stream, and
refuses a file, before its first frame, when a property the container states differs from the
one the frames are measured with. The message names both values and asks for the same tags in
both places.

## Capabilities

### Modified Capabilities

- `decoding` refuses a file whose container states other colours than its frames are measured
  with.

## Impact

Such files get exit code 2 instead of a verdict. Files whose container states nothing, or what the
stream states, are read as before, and so are files whose two tags name curves seizurecheck
measures alike, HLG streams whose container keeps the BT.2020 curve of their parameter sets, and
MXF files whose one label for gamma 2.2 and 2.8 FFmpeg reads as 2.2. Motion JPEG that FFmpeg
writes with the BT.709 matrix in its container is refused, as FFmpeg decodes it with the matrix
of BT.601.
