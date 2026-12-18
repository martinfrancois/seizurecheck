## Why

FFmpeg's `png_pipe` reader hands a second PNG in one file to the decoder as a second frame, while a viewer that stops at the first `IEND` chunk shows only the first picture. A verdict must not rest on a picture no viewer shows.

## What Changes

- **BREAKING**: Refuse a still PNG file read through `png_pipe` when a second packet starts with a PNG or MNG signature after the first picture, naming the byte where the second PNG starts. Such a file previously received a verdict on both pictures.
- Single PNG files and animated PNG files read through the `apng` reader are unchanged.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a second PNG after the first in a `png_pipe` file ends decoding with an error naming its byte.

## Impact

Affects `seizurecheck-decode` packet checks for `png_pipe` streams (`PngPipe`), the `still-written-twice.png` decoder fixture and its `refused` entry in `digests.txt`. No standard's analysis version changes before 1.0.0.
