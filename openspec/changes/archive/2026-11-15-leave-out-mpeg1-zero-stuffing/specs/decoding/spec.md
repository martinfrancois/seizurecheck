## ADDED Requirements

### Requirement: Zero stuffing after the last slice of an MPEG-1 picture

The decoder SHALL leave out 3 or more zero bytes ending an MPEG-1 video packet whose last start
code is a slice's, keeping the first when the byte before ends in a set bit, only where the group's
temporal references are 0 to n - 1 in display order, the next group's time code is n pictures
later and the next packet starts with a picture or sequence header; otherwise FFmpeg SHALL read the
packet whole. Why:
`docs/adr/0172-zero-stuffing-after-the-last-slice-of-an-mpeg-1-picture-is-left-out.md`.

#### Scenario: Stuffing that the next group confirms

- **WHEN** an MPEG-1 video stream holds 324 zero bytes after the last picture of its first group
  of 3 pictures, or after the second picture of its second group, and each next group's time
  code counts the group's pictures
- **THEN** its 9 frames are yielded with the pixels and times of the stream without them

#### Scenario: Two and three zero bytes after a slice

- **WHEN** a packet ends in a slice and 2 zero bytes, or in a slice and 3 zero bytes
- **THEN** the first keeps its length and the second is read without the 3 bytes

#### Scenario: A next group one picture off

- **WHEN** a group of 3 pictures with stuffing is followed by a group whose time code is 2 or 4
  pictures later
- **THEN** the packet keeps its zero bytes

#### Scenario: A group header after the zero bytes

- **WHEN** the zero bytes after the last picture of a group are followed by a bare group header
- **THEN** the packet keeps its zero bytes

#### Scenario: A sequence header after the zero bytes

- **WHEN** the zero bytes after the last picture of a group are followed by a sequence header
  and then the group header, and the groups count every picture
- **THEN** the packet is read without them

#### Scenario: A group of 1,024 and of 1,025 packets

- **WHEN** a group with stuffing has 1,024 packets, or 1,025
- **THEN** the first can still be shown complete and the second keeps its zero bytes

#### Scenario: Pictures or a sequence header overwritten with zeros

- **WHEN** a picture in the middle of a group, the first or last picture of a group, the last
  picture of the stream, a whole group, two pictures, or the sequence header before a group are
  overwritten with zeros
- **THEN** decoding ends with an error that quotes the end mismatch

#### Scenario: Stuffing in the last group

- **WHEN** the zero bytes follow a picture of the last group of the stream
- **THEN** decoding ends with an error that quotes the end mismatch

#### Scenario: Set bits after the last slice

- **WHEN** the 324 bytes after the first group all have every bit set, or only their first bit
- **THEN** decoding ends with an error that quotes the end mismatch
