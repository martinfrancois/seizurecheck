# Decision review

## Does this change make a lasting decision?

Yes. It decides that seizurecheck takes out the part of FFmpeg's shift that differs between the pictures of a track.

## Decision records of this change

- Added `docs/adr/0736-the-shift-ffmpeg-adds-to-a-part-of-the-frame-times-is-taken-out.md`.

## Records in force that this change relies on

- ADR 0077 keeps the frame times a file states.
- ADR 0308 applies the edit list and refuses fragments with a negative composition offset beside one.
- ADR 0032 raises the analysis version where a verdict can change.
