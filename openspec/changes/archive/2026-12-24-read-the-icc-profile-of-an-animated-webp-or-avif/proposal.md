# Proposal

## Why

[Issue 916](https://github.com/martinfrancois/seizurecheck/issues/916): an animated WebP or AVIF with an
embedded ICC profile was measured as if it had none, and the report said that it states no colours. A
profile with another curve moves the light of every grey, so a flash could be missed.

## What Changes

- An animated WebP or AVIF with a profile that a PNG may have is measured with the colours of the profile.
- One with any other profile gets no verdict, and the message names the profile. Neither does one whose
  profiles, header or other colours contradict each other.
- The analysis version of every rule set goes up.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a new requirement on the ICC profile of an animated WebP or AVIF.

## Impact

The recognition of a profile moves from `png.rs` to `icc.rs` in `crates/seizurecheck-decode/src`, and
`mp4.rs` and the new `webp.rs` read the profile out of the file. Files without a profile are measured as before.
