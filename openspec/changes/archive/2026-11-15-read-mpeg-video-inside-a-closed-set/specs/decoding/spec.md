## ADDED Requirements

### Requirement: MPEG-1 and MPEG-2 video inside the set the decoder reads

The decoder SHALL yield the frames of an MPEG-1 or MPEG-2 video stream only when it has read
every start code of the stream, every header and extension, and the start of every slice, and
has found each inside the set that
`docs/adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md` states. For
any other stream it SHALL end with an error that names what it found.

#### Scenario: A stream of FFmpeg's encoders

- **WHEN** an MPEG-1 or an MPEG-2 stream of I, P and B frame pictures comes from FFmpeg's
  encoder, as an elementary, program or transport stream or in Matroska
- **THEN** every frame is yielded

#### Scenario: A start code outside a video stream

- **WHEN** an MPEG-2 stream holds the reserved start code `00 00 01 B0` before a picture
- **THEN** decoding ends with an error that names the start code 000001B0

#### Scenario: An extension where the syntax has none

- **WHEN** a sequence extension follows a group of pictures header, or an extension start code
  stands in an MPEG-1 stream
- **THEN** decoding ends with an error that names the extension and where it stands

#### Scenario: A group of pictures without its I picture

- **WHEN** the first picture after a group of pictures header is a P picture
- **THEN** decoding ends with an error that says the group does not start with an I picture

#### Scenario: A recording that starts inside a sequence

- **WHEN** a stream starts with a P picture, before its first sequence header
- **THEN** opening ends with an error that says the stream starts with a picture that is not an
  I picture, as a recording cut out of a longer stream does

#### Scenario: A slice written twice

- **WHEN** a picture of three macroblock rows has the slice of its second row twice and none
  for its third
- **THEN** decoding ends with an error that says a slice does not start after the slice before
  it

#### Scenario: A field picture

- **WHEN** a picture of an MPEG-2 stream is coded as one field of a frame
- **THEN** decoding ends with an error that names the field picture

#### Scenario: A picture or a start code cut between two packets

- **WHEN** a packet after the first does not start with a start code, or a packet ends after a
  header and holds no whole picture, or a packet ends in a start code prefix
- **THEN** decoding ends with an error that says FFmpeg reads each packet on its own and misses
  what is cut

#### Scenario: More than one picture in a packet

- **WHEN** a Matroska packet holds a picture header after the slices of a picture
- **THEN** decoding ends with an error that says the packet holds more than one picture

#### Scenario: A sequence end code that does not end a packet after a slice

- **WHEN** a sequence end code stands at the start of a Matroska packet or alone in one
- **THEN** decoding ends with an error that says FFmpeg reads past such a code

#### Scenario: User data before a sequence end code

- **WHEN** user data follows the last slice of a picture, before a sequence end code, in the
  middle of the stream or at its end
- **THEN** decoding ends with an error that names the user data and says the syntax has none
  where it stands

#### Scenario: A sequence header with other values

- **WHEN** an MPEG-1 sequence follows an MPEG-2 one, or a sequence that sets `low_delay` follows
  one that does not, or the size, chroma format or colour description changes, with no sequence
  end code between them, or a Matroska track of an MPEG-1 stream stores an MPEG-2 sequence header
  as its decoder configuration
- **THEN** decoding ends with an error that says FFmpeg reads the header as a repeat

#### Scenario: Other quantiser matrices

- **WHEN** a repeated sequence header loads other quantiser matrices
- **THEN** every frame is yielded

#### Scenario: A decoder configuration with more than a sequence header

- **WHEN** the decoder configuration a container stores holds a picture, a second sequence
  header, or anything after its group of pictures header
- **THEN** decoding ends with an error that says the configuration holds more than a sequence
  header, its extensions and a group of pictures header

#### Scenario: A group header only in the decoder configuration

- **WHEN** the decoder configuration ends in a group of pictures header, and the first packet
  starts with a sequence header and no group of pictures header
- **THEN** decoding ends with an error that names the configuration's group of pictures header

#### Scenario: A codec tag FFmpeg decodes another way

- **WHEN** an AVI file stores an MPEG-2 stream under the code VCR2, for which FFmpeg swaps the
  two chroma planes
- **THEN** decoding ends with an error that names the code VCR2

#### Scenario: The mark of the TMPGEnc encoder

- **WHEN** user data in a packet or in the decoder configuration holds `\0TMPGEXS\0` at one of
  its first 20 positions
- **THEN** decoding ends with an error that says FFmpeg decodes every picture with a workaround
  for that encoder

#### Scenario: The mark past the positions FFmpeg looks at

- **WHEN** user data holds `\0TMPGEXS\0` from its 21st position on
- **THEN** the user data is read as any other

#### Scenario: Frame rate codes 8 and 9

- **WHEN** a sequence header has the frame rate code 8, or 9
- **THEN** the first is read and the second ends decoding with an error that names the code

#### Scenario: Aspect ratio codes at the end of the tables

- **WHEN** an MPEG-2 sequence header has the aspect ratio code 4, or 5, and an MPEG-1 sequence
  header has 14, or 15
- **THEN** 4 and 14 are read, and 5 and 15 end decoding with an error that names the code

#### Scenario: 175 and 176 macroblock rows

- **WHEN** a progressive sequence is 2,800 lines high, or 2,801, or an interlaced sequence is
  2,784 lines high, or 2,785
- **THEN** the first of each pair is read, and the second ends decoding with an error that
  names pictures of more than 175 macroblock rows

#### Scenario: Vector range codes 9 and 10

- **WHEN** a picture coding extension has the code 9 for vectors its picture uses, or 10
- **THEN** the first is read and the second ends decoding with an error that names the code

#### Scenario: Chroma formats and the intra DC precision

- **WHEN** a sequence is 4:2:2, or 4:4:4, and a picture has an intra DC precision of 10 bits, or
  11
- **THEN** 4:2:2 and 10 bits are read, and 4:4:4 and 11 bits end decoding with an error that
  names them

#### Scenario: Zero bytes before the first start code

- **WHEN** zero bytes stand before the first start code of the stream, or of a later packet
- **THEN** the first stream decodes to the frames of the stream without them, and the second
  ends decoding with an error

### Requirement: FFmpeg finds the start codes the decoder read

The decoder SHALL compare the start codes it read in each packet of an MPEG-1 or MPEG-2 video
stream with the ones FFmpeg's decoder reports for that packet, before it yields the next frame.
It SHALL end with an error when they differ or FFmpeg reports none, and the error SHALL name the
packet's place in the file when the container gives one. Why:
`docs/adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md`.

#### Scenario: A start code in the data of a slice

- **WHEN** the first slice of a picture holds a coefficient escape with the level 0 whose bits
  form the start code of a second slice, which FFmpeg reads as coefficients
- **THEN** decoding ends with an error that says FFmpeg did not find the start codes seizurecheck
  read in a packet, at the byte of that packet and before a frame of it is yielded

#### Scenario: A stream FFmpeg and the decoder read alike

- **WHEN** an MPEG-2 stream comes from FFmpeg's encoder
- **THEN** every frame is yielded

### Requirement: A refusal says whether the file is damaged or its layout is not read

For an MPEG-1 or MPEG-2 video stream outside the set, the decoder's error SHALL say that seizurecheck
does not read the layout of the video and what the stream has. It SHALL say that the file is
damaged only for a sequence error code, an element that ends before its last field, a picture
with a part that no slice codes, and what FFmpeg reports. Why:
`docs/adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md`.

#### Scenario: A layout that is not read

- **WHEN** a picture of an MPEG-2 stream is coded as a field picture
- **THEN** the error reads "seizurecheck does not read the layout of the video at frame 1, at or
  shortly before the packet at byte 290: a picture coded as one field of a frame (a field
  picture)"

#### Scenario: A picture cut short

- **WHEN** an MPEG-2 stream stops inside its last picture, or its last picture lacks the slice of
  its last macroblock row
- **THEN** the error says the file is damaged and that the last macroblock row of a picture has
  no slice

#### Scenario: A part of a picture that no slice codes

- **WHEN** zeros stand in place of the first slice of an MPEG-1 picture, or an MPEG-2 picture
  lacks the slice of a macroblock row that is not its last
- **THEN** the error says the file is damaged and that part of the picture is not coded

#### Scenario: A sequence error code

- **WHEN** a stream holds a sequence error code
- **THEN** the error says the file is damaged

#### Scenario: The last slice of an MPEG-1 picture is missing

- **WHEN** an MPEG-1 picture lacks its last slice
- **THEN** the error says the file is damaged and quotes what FFmpeg reports

### Requirement: B pictures before the second reference picture of a stream

The decoder SHALL yield B pictures that stand before the second I or P picture of an MPEG-1 or
MPEG-2 stream, and count them in its notes, when the last group of pictures header marks its
group closed, and SHALL leave them out when the group is open. This is an interpretation, settled
in `docs/adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md`.

#### Scenario: An open group at the start

- **WHEN** a stream starts with an open group that stores the pictures I1 B0 P3 B2
- **THEN** 5 frames of its 6 pictures are yielded and no B picture is counted

#### Scenario: A group marked closed at the start

- **WHEN** the same stream has `closed_gop` set in its first group of pictures header
- **THEN** 6 frames are yielded and 1 B picture is counted

#### Scenario: B pictures later in the stream

- **WHEN** B pictures follow the second I or P picture of a stream
- **THEN** no B picture is counted

### Requirement: Zero bytes that are not shown to be stuffing

The decoder SHALL itself refuse an MPEG-1 or MPEG-2 video stream that has 3 or more zero bytes
after the last slice of a picture and does not show them to be stuffing, with an error that says
so, and SHALL not leave that to FFmpeg. Why:
`docs/adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md`.

#### Scenario: Zero bytes in an MPEG-2 stream

- **WHEN** 3 or more zero bytes follow the last slice of a picture of an MPEG-2 stream
- **THEN** decoding ends with an error that says the stream does not show the zero bytes to be
  stuffing

#### Scenario: Zero bytes in the last group of an MPEG-1 stream

- **WHEN** 324 zero bytes follow a picture of the last group of an MPEG-1 stream
- **THEN** decoding ends with the same error, and no message of FFmpeg is quoted

## MODIFIED Requirements

### Requirement: Damage is an error

The decoder SHALL end with an error, and SHALL never end as if the video were complete, when a
packet or a frame is marked as corrupt, when the index places a frame beyond the end of the file,
when a call into the decoding library fails, or when that library logs an error. The error SHALL
name the frame at which it surfaced, counted from 1 for the first frame of the file, and, when
known, the byte offset of the last packet read, which is the damaged packet or one shortly after
it.

#### Scenario: A file cut off before its last frame

- **WHEN** an MP4 file is cut right before the data of its last frame
- **THEN** opening fails with an error that says the index places a frame beyond the end of the
  file, with the file's length

#### Scenario: Damage the library only logs

- **WHEN** one byte inside a frame of an FFV1 file is changed, so that the slice checksum is wrong
- **THEN** decoding ends with an error that quotes the checksum mismatch

#### Scenario: A lost packet

- **WHEN** one 188-byte packet is missing from the middle of an MPEG transport stream
- **THEN** decoding ends with an error that says the packet is marked as corrupt

#### Scenario: Damage in the first frame

- **WHEN** the first frame of a file cannot be decoded
- **THEN** the error names frame 1

### Requirement: Zero stuffing after the last slice of an MPEG-1 picture

The decoder SHALL leave out 3 or more zero bytes ending an MPEG-1 video packet whose last start
code is a slice's, keeping the first when the byte before ends in a set bit, only where the group's
temporal references are 0 to n - 1 in display order, the next group's time code is n pictures
later and the next packet starts with a picture or sequence header; otherwise it SHALL refuse
the file. Why:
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
- **THEN** the zero bytes are not shown to be stuffing

#### Scenario: A group header after the zero bytes

- **WHEN** the zero bytes after the last picture of a group are followed by a bare group header
- **THEN** the zero bytes are not shown to be stuffing

#### Scenario: A sequence header after the zero bytes

- **WHEN** the zero bytes after the last picture of a group are followed by a sequence header
  and then the group header, and the groups count every picture
- **THEN** the packet is read without them

#### Scenario: A group of 1,024 and of 1,025 packets

- **WHEN** a group with stuffing has 1,024 packets, or 1,025
- **THEN** the first can still be shown complete and the zero bytes of the second are not shown
  to be stuffing

#### Scenario: Pictures or a sequence header overwritten with zeros

- **WHEN** a picture in the middle of a group, the first or last picture of a group, the last
  picture of the stream, a whole group, two pictures, or the sequence header before a group are
  overwritten with zeros
- **THEN** decoding ends with an error that says the stream does not show the zero bytes to be
  stuffing

#### Scenario: Stuffing in the last group

- **WHEN** the zero bytes follow a picture of the last group of the stream
- **THEN** decoding ends with an error that says the stream does not show the zero bytes to be
  stuffing

#### Scenario: Set bits after the last slice

- **WHEN** the 324 bytes after the first group all have every bit set, or only their first bit
- **THEN** decoding ends with an error that quotes the end mismatch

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
- **THEN** decoding ends with an error that names the field picture

#### Scenario: A new sequence that does not start with an I picture

- **WHEN** the first picture after the code is a P or a B picture, in an open or a closed group
- **THEN** decoding ends with an error that says the sequence starts with a picture that is not
  an I picture

#### Scenario: Something other than a sequence after the code

- **WHEN** the rest of a slice, a group header or zero bytes follow the code
- **THEN** decoding ends with an error

#### Scenario: Damage around the code

- **WHEN** a set bit lies between the last slice and the code, the last slice is cut short
  before the code, the code is written into a slice, or the slice of the last row is missing
  before the code
- **THEN** decoding ends with an error that says the file is damaged

## REMOVED Requirements

### Requirement: A sequence end code FFmpeg reads past, and a sequence header that changes

**Reason**: The refusals of this requirement are part of the set of the requirement "MPEG-1 and
MPEG-2 video inside the set the decoder reads", which also refuses a code FFmpeg reads past at
the end of the stream.

**Migration**: None. Each of its scenarios is a scenario of the new requirement, but "A code
FFmpeg reads past at the end of the stream", which is refused now.
