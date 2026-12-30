# Decision review

## Does this change make a lasting decision?

Yes. It decides which bytes at the end of an MP4 file without fragments count as a cut.

## Decision records of this change

- Added `docs/adr/0734-bytes-after-the-last-box-of-an-mp4-file-are-left-alone.md`.

## Records in force that this change relies on

- ADR 0308 applies the edit list and refuses fragments with a negative composition offset.
- ADR 0236 checks every top-level box of a fragmented file.
- ADR 0317 refuses a cut file and gives a finished one its verdict.
