## MODIFIED Requirements

### Requirement: Damage that leaves no sign

A file that lost frames and is still well formed can give none of the signs above, and so can a
file with a changed byte in the coded pictures of most codecs. The decoder SHALL decode such a
file as it is, so a decoding without an error is no proof that the file is complete or
undamaged. ADR 0080 and ADR 0202 in `docs/adr/` name the cases.

#### Scenario: A bare stream cut at a frame boundary

- **WHEN** a bare H.264 stream of 9 frames, which has no index and states no length, is cut
  right before its last packet
- **THEN** 8 frames are yielded and no error

#### Scenario: A missing frame that nothing depends on

- **WHEN** the stream with two frames nothing depends on after each other frame is written
  without the first of them
- **THEN** 8 frames are yielded and no error

## ADDED Requirements

### Requirement: Damage inside an AV1 tile

The decoder SHALL decode AV1 in strict mode, so that the decoding library checks the bits after
the last symbol of each tile and ends the decoding with an error where they are wrong. Why:
`docs/adr/0202-av1-is-decoded-in-strict-mode-and-other-codecs-can-hide-damage.md`.

#### Scenario: A changed byte inside an AV1 tile

- **WHEN** one byte inside the second frame of an AV1 file is changed, so that the tile decodes
  to another picture
- **THEN** decoding ends with an error after the first frame
