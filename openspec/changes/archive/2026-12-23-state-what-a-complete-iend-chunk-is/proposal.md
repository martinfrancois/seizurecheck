# Proposal

## Why

The requirement on the mark that ends a GIF or an animated PNG asks for "a complete `IEND`
chunk" and leaves what that is to its scenarios
([issue 545](https://github.com/martinfrancois/seizurecheck/issues/545)). The decoder counts the
chunk only when it states no data and holds the CRC every `IEND` chunk has.

## What Changes

No behaviour changes.

- The requirement says what a complete `IEND` chunk is.
- ADR 0540 records the condition, which the change that added it had written into the accepted
  ADR 0304. ADR 0304 gets its decision back as it was made, and a note that names ADR 0540.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: one requirement names the condition its scenarios already test.

## Impact

No code, test or verdict changes. One comment in `crates/seizurecheck-decode/src/apng.rs` points at
the new record.
