## ADDED Requirements

### Requirement: Zero stuffing left out is listed

When the decoder leaves out the zero stuffing after the last slice of MPEG-1 pictures, each
verdict SHALL list that as an interpretation, with the number of pictures and, when the
container gives it, the byte where the packet of the first starts.

#### Scenario: One picture with stuffing left out

- **WHEN** a user checks an MPEG-1 stream whose zero stuffing after one picture's last slice the
  groups of pictures show to be stuffing
- **THEN** every verdict lists the interpretation that the zero bytes after the last slice of 1
  picture were left out, with the byte where its packet starts
