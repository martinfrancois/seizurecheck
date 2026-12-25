# Decision review

## Does this change make a lasting decision?

No new one. The rule for a video with an ICC profile now reaches a sample entry that is the header of a stream.

## Decision records of this change

- Updated `docs/adr/0617-a-video-with-an-icc-profile-is-measured-with-its-colours.md`.

## Records in force that this change relies on

- ADR 0617 has the rule for an ICC profile in the sample entry of an MP4 or MOV video.
- ADR 0621 has the search in the header of a JPEG 2000 stream, which stays for headers that are no sample entry.
- ADR 0032 has the rule for the analysis versions.
