# Proposal

## Why

A file with a damaged byte in its coded pictures can decode to other pictures without any sign
from FFmpeg, and then gets a verdict on pictures it was not encoded with. A trial of 40 damaged
copies per codec found this in most codecs seizurecheck reads. AV1 is the one codec among them whose
format lets the decoder find such damage: a tile's data ends with fixed trailing bits, and dav1d
checks them in strict mode.

Issue: [A damaged file whose decoder gives no sign of the damage gets a verdict on other
pictures](https://github.com/martinfrancois/seizurecheck/issues/193).

## What Changes

- The AV1 decoder runs in strict mode, so dav1d checks the bits after the last symbol of each
  tile. Of 520 damaged AV1 copies, 514 are refused where 440 were before; 5 decode to the same
  frames and 1 is still read with other pictures.
- No undamaged AV1 file that was tried is refused: 22 conformance streams, the fixtures, 13
  encoder outputs and the two AV1 clips of the real footage.
- `docs/what-a-pass-does-not-cover.md` names the damage that the other codecs do not notice.
- No analysis version changes: no undamaged file gets another verdict.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: damage in the coded data of an AV1 tile is an error, and damage that leaves no sign
  includes changed bytes in the coded pictures of most other codecs.

## Impact

- `crates/seizurecheck-decode/src/ffi/mod.rs`
- A new fixture, `damaged-data-av1.ivf`, and its test
- ADR 0202, a note in ADR 0080
