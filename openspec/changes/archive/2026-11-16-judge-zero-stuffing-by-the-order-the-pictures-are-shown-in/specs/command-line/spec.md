## ADDED Requirements

### Requirement: Zero bytes read as stuffing are listed

When the decoder reads 4 or more zero bytes after the last slice of MPEG-1 or MPEG-2 pictures
as stuffing, each verdict SHALL list that as the interpretation `zero-bytes-read-as-stuffing`,
with the number of pictures and, when the container gives it, the byte where the packet of the
first starts.

#### Scenario: One picture with zero stuffing

- **WHEN** a user checks an MPEG-1 stream with 324 zero bytes after the last slice of one
  picture, and the pictures around them are numbered without a gap
- **THEN** every verdict lists the interpretation that the zero bytes after the last slice of 1
  picture were read as stuffing, in the packet that starts at byte 452

## REMOVED Requirements

### Requirement: Zero stuffing left out is listed

**Reason**: The decoder no longer leaves the zero bytes out. The requirement "Zero bytes read as
stuffing are listed" replaces it.

**Migration**: A reader of the JSON report that looks for the interpretation
`zero-stuffing-left-out` looks for `zero-bytes-read-as-stuffing`.
