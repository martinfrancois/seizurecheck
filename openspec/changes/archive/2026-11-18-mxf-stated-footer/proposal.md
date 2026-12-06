## Why

An MXF cut in padding before the last video frame reaches EOF without an FFmpeg error.
Its header still points to a missing footer, but the decoder gives a verdict on the prefix.
Issue: https://github.com/martinfrancois/seizurecheck/issues/238

## What Changes

- Check the footer location stated by the MXF header partition against the file.
- Refuse a missing, incomplete or misidentified stated footer as damage.
- Report unstated length when the header does not state a footer location.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: enforce the MXF footer statement before returning a verdict.

## Impact

The decoder adds a bounded read of partition headers. Complete files keep their frames and
verdicts. A damage refusal has no verdict and changes no analysis version.
