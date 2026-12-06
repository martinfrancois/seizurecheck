## ADDED Requirements

### Requirement: An MPEG-2 frame coded as two field pictures

The decoder SHALL yield a frame of an MPEG-2 stream that is coded as two field pictures only
when one packet holds both, the second is the other field of the same frame, the slices of each
cover its field once, and the P field of an I frame predicts from the I field alone. It SHALL
leave out a last frame that the stream ends inside, and SHALL end with an error for any other
field picture. Why:
`docs/adr/0307-a-frame-coded-as-two-field-pictures-is-read-when-one-packet-holds-both.md`.

#### Scenario: A stream of field pictures

- **WHEN** an MPEG-2 stream codes each of its 10 frames as two field pictures, I frames as an I
  field with a P field or as two I fields, with P and B frames, the top or the bottom field
  first, with 4:2:0 or 4:2:2 chroma, as an elementary, a program or a transport stream
- **THEN** its 10 frames are yielded with the samples the standard gives, each one frame period
  after the one before

#### Scenario: A slice of a field picture that stops early

- **WHEN** a slice of a field picture ends after its second macroblock, in the first or in the
  second field picture of a frame
- **THEN** decoding ends with a damage error

#### Scenario: Slices of a field picture that overlap

- **WHEN** one slice of a field picture ends four macroblocks early and another slice codes four
  macroblocks of its row a second time
- **THEN** decoding ends with a damage error that names the macroblock a slice starts at

#### Scenario: A row of a field picture without a slice

- **WHEN** a macroblock row of a field picture has no slice and another row of it has one, and
  the stream does not end with that field picture as a recording that stops there does
- **THEN** decoding ends with a damage error that says part of the picture is not coded

#### Scenario: A field picture without any slice

- **WHEN** the first field picture of a frame has its headers and no slice, and the second
  follows
- **THEN** decoding ends with an error that says a picture header follows a picture coding
  extension
- **WHEN** the second field picture of a frame has its headers and no slice, and its packet
  ends there
- **THEN** decoding ends with an error that says the packet holds no whole picture

#### Scenario: Zero bytes where a field picture was

- **WHEN** zero bytes stand where the second field picture of a frame was
- **THEN** decoding ends with an error that names the zero bytes between two field pictures

#### Scenario: 16 and 17 zero bytes between two field pictures

- **WHEN** 16 zero bytes stand between the two field pictures of a frame
- **THEN** the frame is read
- **WHEN** 17 zero bytes stand there
- **THEN** decoding ends with an error that names the zero bytes between two field pictures

#### Scenario: Field pictures of two frames

- **WHEN** the second field picture of a packet has another temporal reference than the first,
  or the parity of the first
- **THEN** decoding ends with a damage error that says the two are not the fields of one frame

#### Scenario: A second picture that cannot follow the first field picture

- **WHEN** a frame picture follows a first field picture in its packet, or a field picture of
  a coding type that ISO/IEC 13818-2 (2000) clause 6.1.1.4.1 does not put after the first, as
  a B field after an I field or an I field after a P field
- **THEN** decoding ends with a damage error that names what follows the first field picture

#### Scenario: A field picture with the flags of a frame

- **WHEN** a field picture sets `top_field_first`, `repeat_first_field` or `progressive_frame`
- **THEN** decoding ends with an error that names the flags of the field picture

#### Scenario: One field picture in a packet

- **WHEN** a sequence end code stands between the two field pictures of a frame, so that
  FFmpeg's parser puts each in a packet of its own
- **THEN** decoding ends with an error that says a packet holds one field picture of a frame

#### Scenario: A recording that stops inside its last frame

- **WHEN** a stream ends after the first field picture of a frame, or before the last macroblock
  row of either field picture, without a sequence end code
- **THEN** the frames before that frame are yielded, and the decoder notes that the last picture
  is cut short

#### Scenario: A P field that predicts from before the stream

- **WHEN** a macroblock of the P field picture of the first frame of a stream predicts from the
  field of its own parity
- **THEN** decoding ends with a damage error

#### Scenario: A P field of an I frame that predicts from the frame before

- **WHEN** a later frame is an I field picture with a P field picture, and a macroblock of the P
  field picture predicts from the field of its own parity, which is in the frame before
- **THEN** decoding ends with a damage error that names the macroblock

#### Scenario: B field pictures first in a group marked closed

- **WHEN** a B frame of two field pictures that are the two fields of one frame stands before
  the second I or P picture of a stream, in a group marked `closed_gop` and not `broken_link`
- **THEN** decoding ends with an error that says the mark is checked for frame pictures only
- **AND** when the two field pictures are not the two fields of one frame, decoding ends with
  that damage
- **AND** when the stream ends after the first of the two, the frame is left out as one that the
  recording stops inside

#### Scenario: B field pictures of an open group at the start

- **WHEN** a stream starts with an I field picture with a P field picture, in an open group, and
  two B frames follow before the next reference frame
- **THEN** the two B frames are left out and counted, and the other frames are yielded

## MODIFIED Requirements

### Requirement: A sequence end code after the last slice of an MPEG picture

The decoder SHALL leave out a sequence end code that ends an MPEG-1 or MPEG-2 video packet after a
slice when nothing follows it, or when a new sequence follows that repeats the last sequence
header and sequence extensions set before the code, starts with an I frame picture or two I
field pictures, and has no B picture right after that frame.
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

- **WHEN** the code comes before a sequence whose first frame is an I field picture with a P
  field picture
- **THEN** decoding ends with an error that says the P field picture may predict from a picture
  before the code

#### Scenario: A first frame coded as two I field pictures

- **WHEN** the code comes before a sequence whose first frame is two I field pictures
- **THEN** the packet is read without the code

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

- **WHEN** a picture of a progressive MPEG-2 sequence is marked as one field of a frame
- **THEN** decoding ends with an error that names the flags of the field picture

#### Scenario: A picture or a start code cut between two packets

- **WHEN** a packet after the first does not start with a start code, or a packet ends after a
  header and holds no whole picture, or a packet ends in a start code prefix
- **THEN** decoding ends with an error that says FFmpeg reads each packet on its own and misses
  what is cut

#### Scenario: More than one picture in a packet

- **WHEN** a Matroska packet holds a picture header after the slices of a frame picture, or
  after the slices of the second field picture of a frame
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

For MPEG-1/2 outside the supported set, the error SHALL name the layout not read. It SHALL
report damage for a sequence error code, an incomplete element, missing coded picture area,
or a decoding error other than typed unsupported decoding. Typed unsupported decoding SHALL
be not read, not damage. Why:
`docs/adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md`.

#### Scenario: A layout that is not read

- **WHEN** a picture of a progressive MPEG-2 sequence is marked as a field picture
- **THEN** the error reads "seizurecheck does not read the layout of the video at frame 1, at or
  shortly before the packet at byte 290: a field picture whose picture coding extension sets
  top_field_first, repeat_first_field or progressive_frame, or that stands in a progressive
  sequence"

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
