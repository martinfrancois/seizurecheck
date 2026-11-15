## ADDED Requirements

### Requirement: A sequence end code after the last slice of an MPEG picture

The decoder SHALL leave out a sequence end code that ends an MPEG-1 or MPEG-2 video packet after a
slice when nothing follows it, or when a new sequence follows that repeats the last sequence
header and sequence extensions set before the code, starts with an I picture of a whole frame
and has no B picture right after that frame.
It SHALL refuse the file, saying why, for any other such code. Why:
`docs/adr/0174-a-sequence-end-code-after-the-last-slice-of-a-picture-is-left-out.md`.

#### Scenario: A stream that ends with the code

- **WHEN** an MPEG-1 or an MPEG-2 stream of 9 pictures ends with a sequence end code
- **THEN** its 9 frames are yielded with the pixels and times of the stream without it

#### Scenario: The code between two joined sequences

- **WHEN** two MPEG-1 or two MPEG-2 sequences with the same parameters are joined with a sequence
  end code between them, and the second starts with an I picture and a P picture
- **THEN** the frames are yielded with the pixels and times of the join without the code

#### Scenario: A new sequence with other parameters

- **WHEN** the sequence after the code sets `low_delay` and the one before does not, or the
  other way round, has interlaced instead of progressive frames, is MPEG-1 after MPEG-2, or
  leaves out a sequence display extension set before the code
- **THEN** decoding ends with an error that says the sequence after the code has other
  parameters

#### Scenario: A B picture after the first I picture

- **WHEN** the code comes before a sequence whose picture after its first I picture is a B
  picture, in an open or a closed group
- **THEN** decoding ends with an error that names the B picture

#### Scenario: No B picture after the first I picture

- **WHEN** the code comes before a sequence whose picture after its first I picture is an I or a
  P picture, or which has no other picture
- **THEN** the packet is read without the code

#### Scenario: A first I picture coded as fields

- **WHEN** the code comes before a sequence whose first I picture codes one field of a frame
- **THEN** decoding ends with an error that names the I picture coded as fields

#### Scenario: A new sequence that does not start with an I picture

- **WHEN** the first picture after the code is a P or a B picture, in an open or a closed group
- **THEN** decoding ends with an error that names the missing I picture

#### Scenario: Something other than a sequence after the code

- **WHEN** the rest of a slice, a group header or zero bytes follow the code
- **THEN** decoding ends with an error that says the packet after the code does not start with
  a sequence header

#### Scenario: Damage around the code

- **WHEN** a set bit lies between the last slice and the code, the last slice is cut short
  before the code, the code is written into a slice, or the slice of the last row is missing
  before the code
- **THEN** decoding ends with an error
