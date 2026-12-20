# Decision review

## Does this change make a lasting decision?

Yes. Without a configuration, a specific pair of fields distinguishes HEVC profile 5
from streams whose base layer players can show.

## Decision records of this change

- Added `docs/adr/0423-hevc-frame-metadata-can-identify-dolby-vision-profile-5.md`.

## Records in force that this change relies on

- ADR 0342 checks the configuration of a Dolby Vision stream.
- ADR 0343 refuses the enhancement layer of a pair of tracks.
