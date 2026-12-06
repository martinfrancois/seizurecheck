# Proposal

## Why

Every limit seizurecheck checks is a luminance, a red share or a distance between two colours, and a
video file stores code values. `seizurecheck-core` holds no analysis yet. Transition detection,
counting and every rule set need one agreed input type and one photometry stage that gives the
same numbers on every platform, so this stage comes first.

## What Changes

- Add the `Frame` type to `seizurecheck-core`: size, bit depth from 8 to 16, an integer presentation
  timestamp with a rational time base, packed R'G'B' or planar Y'CbCr samples with 4:4:4, 4:2:2 or
  4:2:0 chroma, a colour description (primaries, transfer function, matrix, range) and the field
  order. A frame that contradicts itself is rejected when it is built.
- Add the colour conversion stage: Y'CbCr to R'G'B' in integers for the BT.601, BT.709 and BT.2020
  non-constant-luminance matrices in narrow and full range.
- Add the photometry stage for SDR content with three photometric models, each with white at
  200 cd/m2: sRGB, BT.1886, and the model fitted to the table in Ofcom's guidance. Per pixel it
  gives luminance in units of 1/65,536 cd/m2, the saturated-red flag, and the u'v' chromaticity
  in units of 1/65,536.
- PQ and HLG content have a place in the types and are refused with an error that names the
  transfer function. No model for them exists yet.
- The command does not change. It still analyses nothing.

## Capabilities

### New Capabilities

- `frame-input`: what a decoded frame must hold for the analysis to accept it, and which frames
  are refused.
- `photometry`: how stored colour values become screen luminance, the saturated-red flag and
  chromaticity, per photometric model, with identical results on every platform.

### Modified Capabilities

None.

## Impact

- New modules in `crates/seizurecheck-core`: `colour`, `frame`, `conversion`, `photometry`.
- New dependency of `seizurecheck-core`: `libm`, for the power function that builds the lookup
  tables. New development dependency: `sha3`, for the table digests in the tests.
- No rule set exists yet, so no analysis version changes.
- Later changes build on this one: transition detection and counting read the photometry planes,
  the decoding crate builds frames, and the HDR change adds the PQ and HLG models.
