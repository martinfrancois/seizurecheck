# Proposal

## Why

FFmpeg names a transfer function for four ranges of values of a PNG `gAMA` chunk and hands on the frames of every other value without a transfer tag. seizurecheck read such a file as sRGB, like a PNG without colour chunks. An animated PNG that states 55,556, which is 1 / 1.8, and flashes between black and the grey 80 five times a second passed all six rule sets (issue 511): the grey is 16.0 cd/m2 on the sRGB curve and 24.8 cd/m2 at the exponent the file states. Browsers follow the chunk, and a program that goes by FFmpeg's tags does not see it, so neither curve alone covers the viewers.

## What Changes

- The decoder reads the `gAMA` chunk before the picture data of a PNG picture, and of the first frame of an animated PNG.
- A file that states a gamma there, has no `iCCP` chunk there, and whose frames carry no transfer tag gets no verdict. The message names the gamma.
- A file with more than one `gAMA` chunk there, or with one that is not four bytes long, gets no verdict.
- Two pictures of a PNG stream state the colours alike only when their colour chunks also stand on the same side of the picture data.
- A `gAMA` chunk of 0 states nothing, and the file is read as sRGB as before.
- The numbers stay at schema 1.0 and analysis version 1 (ADR 0329).

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a PNG that states a gamma FFmpeg names no transfer function for is not filled in as sRGB and gets no verdict.

## Impact

`seizurecheck-decode` (`png.rs`, `ffi/mod.rs`, eleven new fixtures with their lines in `digests.txt`), the command tests of `seizurecheck-cli`, ADR 0346 with notes in ADR 0332, ADR 0196 and ADR 0075, the analysis model and the page of what a pass does not cover. No pinned digest moves, and the one PNG of the real-footage set has no `gAMA` chunk.
