# Proposal

## Why

A replacement H.264 sequence parameter set can reveal a flashing area in one decoder
while the decoder used for analysis keeps it hidden. That file can pass all six rule sets.

## What Changes

- **BREAKING** Give no verdict when a slice uses a picture set whose bound crop and
  current sequence crop show different parts of the picture.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding` checks both visible rectangles before forwarding the packet.

## Impact

Some H.264 files now exit 2. The report format and frame-number checks stay the same.
