# Proposal

## Why

The JSON report gives `decoder_output` as the origin of the field order of Canopus HQ, HQA and HQX video. FFmpeg's
decoders flag no order there: it is read from the header of each picture. In version 0.7.1 the value means the flags of
the decoder, and a fixed value keeps its meaning in every later release (ADR 0631).

## What Changes

- `presentation.field_order_origin` has the new value `picture_header` for an order read from the header of the picture.
- `decoder_output` means the flags of the decoder alone, as in version 0.7.1.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `field-presentation`: a new requirement on the origin of the field order in the JSON report.

## Impact

One more value in the JSON report. The HTML report and the text in the terminal do not name the origin. No verdict
changes.
