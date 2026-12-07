## Why

A Dolby Vision file of profile 5 got a verdict on pictures no player shows
([issue 430](https://github.com/martinfrancois/seizurecheck/issues/430)). Its base layer is in a
colour space of Dolby's own, the file says so in its configuration
(`dv_bl_signal_compatibility_id` 0), and a player makes the picture it shows with the reshaping
that the metadata of each frame describes. seizurecheck read the base layer as a file without
colour tags.

## What Changes

- A video stream whose Dolby Vision configuration states a base layer compatible with nothing
  does not open, whatever its profile and codec. The message names Dolby Vision and the profile.
- A configuration that states profile 5 with another compatibility contradicts itself and does
  not open either, and neither does a stream whose configuration says it holds no base layer.
- Any other Dolby Vision file is read as before, on its base layer.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a new requirement on the Dolby Vision configuration of the video stream.

## Impact

`crates/seizurecheck-decode/src/dolby_vision.rs` (new), the opening of a file in
`crates/seizurecheck-decode/src/ffi/mod.rs`, eight new decoder fixtures, ADR 0342, ADR 0090 marked
as narrowed, `docs/README.md` and the limits page. A file whose configuration states the
compatibility 0, profile 5 or no base layer and that had a verdict gets none. No other verdict changes.
