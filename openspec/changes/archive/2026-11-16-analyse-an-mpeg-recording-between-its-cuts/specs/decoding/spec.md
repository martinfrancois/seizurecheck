## ADDED Requirements

### Requirement: An MPEG recording that starts inside a sequence

When the first packet of an MPEG-1 or MPEG-2 video stream holds no sequence header and starts
inside a picture, with a start code that cannot come first, without a header the container
stores, or with a picture that is not an I picture, the decoder SHALL leave out and count every
packet before the first that holds a sequence header, and read that one as the stream's first.
Why:
`docs/adr/0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md`.

#### Scenario: A stream that starts with a P picture

- **WHEN** an MPEG-2 stream of 9 pictures starts at its second picture, a P picture, 2 packets
  before the next sequence header
- **THEN** the frames 4 to 8 of the whole stream are yielded, and the notes count 2 packets and
  1 B picture left out

#### Scenario: A stream that starts inside a slice

- **WHEN** the same stream starts inside the last slice of its second picture
- **THEN** the rest of the slice and the picture after it are left out as 1 packet

#### Scenario: A sequence header before a P picture

- **WHEN** the first packet that holds a sequence header holds a P picture, and a later one
  holds an I picture
- **THEN** opening ends with an error at the first of the two that says the stream starts with
  a picture that is not an I picture: FFmpeg took the decoder configuration and the frame rate
  from that header

#### Scenario: A sequence header inside a packet

- **WHEN** the first packet that holds a sequence header does not start with it
- **THEN** that packet is not left out, and the file is refused for it

#### Scenario: A stream that starts at a group header

- **WHEN** an MPEG-2 stream starts with a group header and an I picture, as an elementary stream
  or in a Matroska track without a decoder configuration, and its first sequence header comes
  3 packets later with other quantiser matrices
- **THEN** the 3 packets are left out, and the 3 frames of the pictures after that header are
  yielded

#### Scenario: A sequence header that only the container stores

- **WHEN** the same packets are in a Matroska track whose decoder configuration is the sequence
  header of the first group
- **THEN** all 6 frames are yielded and no packet is left out

#### Scenario: A sequence after a sequence end code

- **WHEN** a sequence that follows a sequence end code starts with a P picture
- **THEN** decoding ends with an error that says the sequence starts with a picture that is not
  an I picture

#### Scenario: What FFmpeg logs while it opens a transport stream cut at the start

- **WHEN** a transport stream starts inside a picture, and FFmpeg's own video decoder logs
  "Invalid frame dimensions 0x0" for the pictures before the first sequence header while the
  file opens
- **THEN** the messages do not end the decoding, and 4 frames are yielded

### Requirement: An extension of a sequence header before the first sequence header of an MPEG recording

The decoder SHALL NOT leave out a packet before the first sequence header of an MPEG-1 or MPEG-2
video stream that holds a sequence extension or a sequence display extension. It SHALL end with
an error that it does not read the video because one of the two stands before that header: FFmpeg
takes the order of the frames, the frame rate and the colours of the stream from such an
extension. Why:
`docs/adr/0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md`.

#### Scenario: A sequence display extension before the first sequence header

- **WHEN** a packet with a sequence display extension that states BT.2020 and PQ and a P picture
  comes before a whole MPEG-2 stream that states no colours
- **THEN** the file is refused with an error that says a sequence extension or a sequence
  display extension stands before the first sequence header, and no frame is yielded

#### Scenario: A sequence extension in a track that stores its sequence header

- **WHEN** the first packet of a Matroska track that stores a sequence header holds a sequence
  extension with `low_delay` and a P picture
- **THEN** the packet is not left out, and the file is refused for it

### Requirement: The last picture of an MPEG-2 recording that stops inside it

The decoder SHALL leave out the last packet of an MPEG-2 video stream and say so in its notes
when its picture has no slice for its last macroblock row and the packet holds no sequence end
code. It SHALL NOT send the packet to FFmpeg's decoder. When another packet follows such a
packet, the decoder SHALL end with an error that says the file is damaged. Why:
`docs/adr/0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md`.

#### Scenario: A stream that stops inside the first slice of its last picture

- **WHEN** an MPEG-2 stream of 9 pictures with 2 macroblock rows stops inside the first slice of
  its last picture
- **THEN** 8 frames are yielded with the pixels of the whole stream, and the notes say that the
  last picture was left out

#### Scenario: A last picture that lacks only its last row

- **WHEN** the last picture of a stream of 6 pictures with 3 macroblock rows has the slices of
  its first 2 rows
- **THEN** 5 frames are yielded, and the notes say that the last picture was left out

#### Scenario: A sequence end code after the cut picture

- **WHEN** a sequence end code follows a last picture without the slice of its last row, at
  once or after zero bytes
- **THEN** the error says the file is damaged and that the last macroblock row of a picture has
  no slice

#### Scenario: An MPEG-1 stream that stops inside a slice

- **WHEN** an MPEG-1 stream stops inside a slice of its last picture
- **THEN** the error says the file is damaged and quotes what FFmpeg reports

### Requirement: Zero bytes in the last packet of an MPEG stream

When an MPEG-1 or MPEG-2 video stream ends without a sequence end code, the decoder SHALL yield
the frame of a last packet with 4 or more zero bytes after its last slice whatever the temporal
references of the pictures left show, and count them as stuffing only when each reference
follows. Before a last picture that is left out, it SHALL first decide them with the headers of
that picture. Why:
`docs/adr/0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md`.

#### Scenario: Zeros in place of the last picture

- **WHEN** the last picture of an MPEG-1 stream of 9 pictures, a B picture shown before the
  last I picture, is overwritten with zeros
- **THEN** 8 frames are yielded with the pixels of the stream without them, and the notes count
  no zero stuffing

#### Scenario: Zero bytes that the references show to be stuffing

- **WHEN** the stream ends while zero bytes wait, and each reference of the pictures left
  follows
- **THEN** the zero bytes are counted as stuffing

#### Scenario: Zero bytes before a B picture that is cut short

- **WHEN** zero bytes follow a P picture, and the stream stops inside the B picture after it
- **THEN** the zero bytes are stuffing when the temporal reference of the B picture follows the
  picture shown before it, and the file is refused when it does not

#### Scenario: Zero bytes before an I or P picture that is cut short

- **WHEN** zero bytes follow a picture, and the stream stops inside the I or P picture after it
- **THEN** the file is refused when the I or P picture before does not follow the pictures
  shown before it. Otherwise the zero bytes that the headers of the cut picture do not show to
  be stuffing are sent and not counted as stuffing

#### Scenario: Zeros for a picture before a last picture that is cut short

- **WHEN** an MPEG-2 stream at a constant bit rate has zeros in place of a B picture that is
  shown before a P picture, and stops inside the picture after the zeros
- **THEN** decoding ends after 3 frames with an error that says the stream does not show the
  zero bytes to be stuffing

## MODIFIED Requirements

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

- **WHEN** a stream starts with a P picture, and a P picture follows its only sequence header,
  which starts the packet at byte 209
- **THEN** opening ends with an error at the packet at byte 209 that says the stream starts with
  a picture that is not an I picture, as a recording cut out of a longer stream does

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

- **WHEN** a picture of an MPEG-2 stream lacks the slice of its last macroblock row, and
  another picture or a sequence end code follows it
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

### Requirement: B pictures before the second reference picture of a stream

The decoder SHALL yield B pictures that stand before the second I or P picture of an MPEG-1 or
MPEG-2 stream when the last group of pictures header marks its group closed, and SHALL leave
them out when the group is open. Its notes SHALL count each kind. Both are interpretations,
settled in
`docs/adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md` and
`docs/adr/0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md`.

#### Scenario: An open group at the start

- **WHEN** a stream starts with an open group that stores the pictures I1 B0 P3 B2
- **THEN** 5 frames of its 6 pictures are yielded, no B picture is counted as decoded on the
  word of the mark, and 1 is counted as left out

#### Scenario: A group marked closed at the start

- **WHEN** the same stream has `closed_gop` set in its first group of pictures header
- **THEN** 6 frames are yielded, 1 B picture is counted as decoded on the word of the mark, and
  none as left out

#### Scenario: B pictures later in the stream

- **WHEN** B pictures follow the second I or P picture of a stream
- **THEN** no B picture is counted either way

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
  last picture of a group, a whole group or two pictures are overwritten with zeros, and a
  picture follows them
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
  reference follows. Before a sequence end code the file is refused when one does not

#### Scenario: A stream cut short after zero stuffing

- **WHEN** an MPEG-2 stream at a constant bit rate stops inside the first slice of its last
  picture
- **THEN** that picture is left out, 8 frames are yielded with the pixels of the whole stream,
  and the notes count the zero bytes of 7 pictures as stuffing
