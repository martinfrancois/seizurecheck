## ADDED Requirements

### Requirement: Zero stuffing after the last slice of an MPEG picture

The decoder SHALL yield the frame of an MPEG-1 or MPEG-2 video packet with 4 or more zero bytes
after its last slice only when each picture shown after them, in the order a decoder shows the
pictures, has the temporal reference that follows the one shown before it, or 0 after a group
header. Otherwise it SHALL refuse the file itself. It SHALL send the zero bytes to FFmpeg with
the packet. Why:
`docs/adr/0183-zero-stuffing-is-judged-by-the-order-the-pictures-are-shown-in.md`.

#### Scenario: Stuffing between pictures that are numbered on

- **WHEN** an MPEG-1 stream of 9 pictures holds 324 zero bytes after the last picture of its
  first group, after the second picture of its second group, before the last packet of its last
  group or after its last picture, or an MPEG-2 stream holds them at the first two places
- **THEN** its 9 frames are yielded with the pixels and times of the stream without them

#### Scenario: The stuffing of an encoder at a constant bit rate

- **WHEN** FFmpeg's MPEG-2 encoder at a constant bit rate fills up 8 of the 9 pictures of a
  stream with zero bytes
- **THEN** its 9 frames are yielded, and the notes count 8 pictures and name byte 290, where the
  packet of the first starts

#### Scenario: 3 and 4 zero bytes after a slice

- **WHEN** a packet ends in a slice and 3 zero bytes, or in a slice and 4
- **THEN** the first is sent at once, and the second waits until its zero bytes are decided

#### Scenario: A temporal reference that does not follow

- **WHEN** the temporal references of a group with stuffing leave a number out, repeat one or
  do not start at 0, or a B picture is shown after the picture its reference puts it before
- **THEN** the zero bytes are not shown to be stuffing

#### Scenario: A picture overwritten with zeros

- **WHEN** a picture in the middle of a group of an MPEG-1 or an MPEG-2 stream, the first or
  last picture of a group, the last picture of the stream, a whole group or two pictures are
  overwritten with zeros
- **THEN** decoding ends with an error that says seizurecheck does not read the layout and that the
  stream does not show the zero bytes to be stuffing

#### Scenario: A sequence without group headers

- **WHEN** an MPEG-2 sequence has no group header, and B pictures are shown before its first I
  picture
- **THEN** the references count on from the first picture shown, and zero bytes are decided
  once an I or P picture of the sequence has been shown

#### Scenario: Zero bytes that stay undecided for 1,024 packets

- **WHEN** 1,023 packets have come since a packet with zero bytes that are not decided, and
  then one more
- **THEN** the zero bytes still wait after the 1,023rd, and with the 1,024th they are not shown
  to be stuffing unless that packet itself decides them

#### Scenario: The end of the stream

- **WHEN** the stream ends, or a sequence end code comes, while zero bytes wait
- **THEN** the pictures that wait are shown, and the zero bytes are stuffing when each
  reference follows

#### Scenario: A stream cut short after zero stuffing

- **WHEN** an MPEG-2 stream at a constant bit rate stops inside its last picture
- **THEN** the error says the file is damaged and that the picture is cut short, not that zero
  bytes are not shown to be stuffing

### Requirement: Zero stuffing at the end of a group of pictures

Where 4 or more zero bytes follow the last picture of a group of pictures, the decoder SHALL
take them for stuffing only when the next packet does not start with a group header and the
next group's time code is this group's plus the pictures of this group. Where that time code
cannot be counted, the next group SHALL show its I picture first. Why:
`docs/adr/0183-zero-stuffing-is-judged-by-the-order-the-pictures-are-shown-in.md`.

#### Scenario: A next group one picture off

- **WHEN** a group of 3 pictures with stuffing is followed by a group whose time code is 2 or 4
  pictures later
- **THEN** the zero bytes are not shown to be stuffing

#### Scenario: A group header after the zero bytes

- **WHEN** the zero bytes after the last picture of a group are followed by a bare group
  header, as when a sequence header was overwritten with zeros
- **THEN** the zero bytes are not shown to be stuffing

#### Scenario: A time code that cannot be counted

- **WHEN** the next group's time code stands still, is one no clock shows, or follows a group
  with a picture that repeats a field, or the next group sets `broken_link`
- **THEN** the zero bytes are stuffing when the next group shows its I picture first, and are
  not shown to be stuffing when it shows a B picture first

#### Scenario: A drop-frame time code

- **WHEN** a group of 2 pictures at 30,000/1,001 pictures per second with a drop-frame time
  code of 00:00:59:28 is followed by a group at 00:01:00:02, or at 00:01:00:03
- **THEN** the first counts the group's pictures and the second does not

#### Scenario: Zeros in place of a joined clip or a sequence end code

- **WHEN** zeros stand in place of the middle clip of three joined MPEG-1 clips, or of the
  sequence end code between two, and the time codes count the pictures that are left
- **THEN** the frames are yielded with the pixels and times of the join without them

#### Scenario: Zeros in place of a picture with a time code to match

- **WHEN** the next group's time code is set to count the 2 pictures that are left, and zeros
  stand in place of the last picture of a group coded I0 P1 P2, or of the P picture of a group
  coded I0 P2 B1
- **THEN** the first stream decodes to the 5 frames every player shows, and in the second the B
  picture would be shown before the I picture, so the zero bytes are not shown to be stuffing

### Requirement: Bits after zero bits in an MPEG slice or in user data

The decoder SHALL run FFmpeg's MPEG-1 and MPEG-2 video decoder without the error detection
`bitstream` and with `compliant`, and SHALL itself refuse a picture in which a slice or user
data has a set bit after 23 or more zero bits in a row. Why:
`docs/adr/0183-zero-stuffing-is-judged-by-the-order-the-pictures-are-shown-in.md`.

#### Scenario: Set bits right after the last slice

- **WHEN** the 324 bytes after the first group of an MPEG-1 stream all have every bit set, or
  only their first bit
- **THEN** decoding ends with an error that quotes FFmpeg's end mismatch

#### Scenario: A set bit far into the zero bytes

- **WHEN** one bit is set after 100 zero bytes that follow the last slice of a picture, which
  FFmpeg decodes without an error
- **THEN** decoding ends with an error that says a slice has more bits after 23 zero bits in a
  row

#### Scenario: 22 and 23 zero bits

- **WHEN** a set bit follows 22 zero bits in the last slice of a picture, in another slice or
  in user data, or 23
- **THEN** the first is read and the second is outside the set

#### Scenario: A run anywhere in a slice

- **WHEN** 23 zero bits and a set bit stand 0 to 40 bytes into the bytes after a slice
- **THEN** each is outside the set, and 22 zero bits at the same places are read

### Requirement: Zero bytes between two slices of an MPEG picture

The decoder SHALL read zero bytes between two slices of an MPEG-1 or MPEG-2 picture as stuffing
while they are fewer than the headers of a picture take: 17 bytes in MPEG-2 and 8 in MPEG-1.
For that many or more it SHALL end with an error that says seizurecheck does not read the layout.
Why: `docs/adr/0183-zero-stuffing-is-judged-by-the-order-the-pictures-are-shown-in.md`.

#### Scenario: 16 and 17 zero bytes in MPEG-2

- **WHEN** 16 zero bytes stand between two slices of an MPEG-2 picture, or 17
- **THEN** the first is read with no interpretation listed, and the second ends decoding

#### Scenario: 7 and 8 zero bytes in MPEG-1

- **WHEN** 7 zero bytes stand between two slices of an MPEG-1 picture, or 8
- **THEN** the first is read and the second ends decoding

#### Scenario: Zeros from the middle of a picture to the middle of the next

- **WHEN** zeros stand from the second slice of one P picture of an MPEG-2 stream to the second
  slice of the next, which FFmpeg decodes as one picture with no error
- **THEN** decoding ends with an error that says as many zero bytes stand between two slices of
  a picture as the headers of a picture take

### Requirement: Zero bytes after a header, an extension or user data

The decoder SHALL read fewer than 4 zero bytes after a header, an extension or user data of an
MPEG-1 or MPEG-2 video stream as stuffing. For 4 or more it SHALL end with an error that says
seizurecheck does not read the layout and names the element they follow. Why:
`docs/adr/0183-zero-stuffing-is-judged-by-the-order-the-pictures-are-shown-in.md`.

#### Scenario: 3 and 4 zero bytes

- **WHEN** 3 zero bytes follow a picture coding extension, a group header or user data, or 4
- **THEN** the first is read and the second ends decoding with an error that names the element

#### Scenario: Zeros in place of the first slice of a picture

- **WHEN** zeros stand in place of the first slice of an MPEG-1 picture
- **THEN** the error reads "4 or more zero bytes follow a picture header, where seizurecheck cannot
  tell stuffing from a part of the stream overwritten with zeros"

#### Scenario: Zeros in place of the last slice of a picture

- **WHEN** zeros stand in place of the last slice of an MPEG-1 picture, where the pictures
  around them are numbered without a gap
- **THEN** the error says the file is damaged and quotes what FFmpeg reports for the
  macroblocks no slice decoded

## MODIFIED Requirements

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

- **WHEN** the first slice of a picture does not start in its first macroblock row, or an
  MPEG-2 picture lacks the slice of a macroblock row that is not its last
- **THEN** the error says the file is damaged and that part of the picture is not coded

#### Scenario: A sequence error code

- **WHEN** a stream holds a sequence error code
- **THEN** the error says the file is damaged

#### Scenario: The last slice of an MPEG-1 picture is missing

- **WHEN** an MPEG-1 picture lacks its last slice
- **THEN** the error says the file is damaged and quotes what FFmpeg reports

## REMOVED Requirements

### Requirement: Zero stuffing after the last slice of an MPEG-1 picture

**Reason**: The zero bytes are no longer left out, and the proof no longer needs an MPEG-1
stream or a next group. The requirements "Zero stuffing after the last slice of an MPEG picture"
and "Zero stuffing at the end of a group of pictures" replace it.

**Migration**: None. Its scenarios are scenarios of the two new requirements, but "Stuffing in
the last group", which decodes now, "Two and three zero bytes after a slice", where the limit
is 4, and "A group of 1,024 and of 1,025 packets", where the limit is on the packets held.

### Requirement: Zero bytes that are not shown to be stuffing

**Reason**: The requirement "Zero stuffing after the last slice of an MPEG picture" says that
the decoder refuses such a file itself, for MPEG-1 and MPEG-2 alike.

**Migration**: None. An MPEG-2 stream with zero stuffing, and an MPEG-1 stream with stuffing in
its last group, decode now when their pictures are numbered without a gap.
