# Decode Display P3 primaries

## Why

The core already describes P3 with the D65 white, but the decoder refuses its `smpte432`
tag. The original `ffv1-unsupported-primaries.mkv` fixture therefore gets no decoded frame.
This completes the Display P3 portion of [issue 15](https://github.com/martinfrancois/seizurecheck/issues/15).

## What changes

Map `smpte432` to `Primaries::P3D65`. Keep the other colour properties as stated, preserve
all fixture bytes, and replace this fixture's refusal pin with its decoded digest.
FCC, DCI-P3 and the other refused tags remain outside this change.

## Capabilities

### Modified capabilities

- `decoding`: accept the Display P3 primaries tag with the existing core description.

## Impact

Only the decoder mapping, its tests, digest recording and documentation change. No new
codec, container, transfer model or analysis version is introduced. Previously decoded
files keep their samples, descriptions and digests.
