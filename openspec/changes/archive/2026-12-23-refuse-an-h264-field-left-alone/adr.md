# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added `docs/adr/0560-an-h264-field-picture-without-the-other-field-of-its-frame-is-refused.md`.

## Records in force that this change relies on

- [ADR 0317](../../../../docs/adr/0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md):
  a file is refused with its reason.
- [ADR 0443](../../../../docs/adr/0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md):
  which messages about references are forgiven at the start of a recording. This change narrows it.
