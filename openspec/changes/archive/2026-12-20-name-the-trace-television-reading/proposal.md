## Why

The Trace Center 2024 proposal gives sRGB content and SDR television a reference luminance each
and does not say which one applies to a file that may play on a computer or on a television.
seizurecheck measures SDR video on the BT.1886 display, as ADR 0042 decided, but the Trace rule
set lists no interpretation for it. The choice decides verdicts: a whole-frame flash between
black and a signal at 0.361 of the range passes when the file is tagged BT.709 and fails when it
is tagged sRGB, and the pass names no reading it rests on (issue 473).

## What Changes

- The Trace rule set gets the interpretation `sdr-video-is-television-on-a-bt1886-display`: SDR
  video is read as SDR television and measured on the BT.1886 display the proposal names for it.
- A Trace verdict on SDR video lists it, on a pass and on a fail, and so does a Trace verdict on a
  file that states a display gamma, which is measured on a television as well.
- It has no lenient reading: the sRGB curve fails more flashes between dark greys and fewer near
  white.
- No verdict and no analysis version changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `trace-2024-proposal`: measuring SDR video on the BT.1886 display is an interpretation that a
  verdict lists.

## Impact

`crates/seizurecheck-core` (the interpretation and the Trace rule set), the core and CLI tests
that list interpretations, ADR 0452, the table of ADR 0165, `docs/README.md` and the Trace
standards page.
