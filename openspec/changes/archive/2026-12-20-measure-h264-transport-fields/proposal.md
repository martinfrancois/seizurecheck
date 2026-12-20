## Why

An H.264 broadcast recording in a transport stream passes ITU-R BT.1702-3 and Ofcom when
the two fields hide a strobe in the woven frames. The same coded pictures copied to MP4
fail both checks. See [issue 613](https://github.com/martinfrancois/seizurecheck/issues/613).

## What changes

- Measure the fields of H.264 frame pictures when the transport stream and the active
  sequence parameter set establish their timing.
- Identify the source of the picture interval in both reports. Keep checking the frames
  when field timing is missing or inconsistent.
- Add a variant to the Rust interval origin enums. Exhaustive matches need a new arm.

## Capabilities

### New capabilities

None.

### Modified capabilities

- `field-presentation` admits H.264 frame pictures in a transport stream.
- `report` names the new interval origin and increments the schema version.

## Impact

The decoder, command and reports share the new origin. The analysis versions change
because the added measurement changes verdicts. No new dependency or option is needed.
