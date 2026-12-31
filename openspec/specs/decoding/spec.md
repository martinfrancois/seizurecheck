# decoding Specification

## Purpose
What seizurecheck reads from a video file or an animated image: which frames, timestamps and colour
description it hands to the analysis, what it reports about the file, how it reads what a file
leaves open, and when it refuses a file instead of analysing it.

## Requirements

### Requirement: Facts of a file

The decoder SHALL open a video file or an animated image by its path and report, before any frame
is taken from it: the container, the codec, the pixel format, which video stream is decoded and
how many the file has, the frame format every frame will have, the time base of the frame
timestamps, and whether the file is an animated image.

#### Scenario: An MP4 file with H.264 video

- **WHEN** an MP4 file with one H.264 stream of 16 by 8 pixels, 8 bits, 4:2:0 and BT.709 tags is
  opened
- **THEN** the container is reported as `mov,mp4,m4a,3gp,3g2,mj2`, the codec as `h264` and the
  pixel format as `yuv420p`
- **AND** the frame format is 16 by 8 pixels at 8 bits, progressive, with the BT.709 colour
  description

#### Scenario: A file that does not exist or is no video

- **WHEN** a missing file, an empty file or a text file is opened
- **THEN** opening fails with an error, and the reason the command prints names the path

### Requirement: What the file states about itself

The decoder SHALL report the frame rate, the duration, the number of frames, the field order, the
shape of a pixel and the turn and mirror of the display matrix where the file states them, and
SHALL report each as absent where it does not. The display matrix and the shape of a pixel SHALL
each be the container's, or else the one FFmpeg gives the first decoded picture. This is an
interpretation, recorded in ADR 0432 and ADR 0436.

#### Scenario: A file that states rate, duration and frame count

- **WHEN** an MP4 file of 9 frames at 25 frames per second is opened
- **THEN** the frame rate is reported as 25, the duration as 0.36 s and the number of frames as 9
- **AND** the pixel shape and the display matrix are reported as absent

#### Scenario: A turn stated in the pictures

- **WHEN** `display-orientation-90.mp4`, whose container has no display matrix and whose H.264
  stream states a turn by 90 degrees counter-clockwise in a display orientation message, or
  `display-orientation-90.hevc`, an HEVC stream that states the same turn, is decoded
- **THEN** the display matrix is reported as a transpose with the columns reversed, as for a
  container's matrix of that turn

### Requirement: Frames in presentation order with unchanged code values

The decoder SHALL yield the frames of the stream one at a time, in the order they are shown, as
frames the analysis core accepts. Every frame SHALL have the frame format reported for the file.
The code values of a picture of that size and colour description SHALL be the ones the decoder
produced: no colour conversion, no scaling and no change of bit depth. Only a picture with opacity
gets other code values, by the requirement "Transparent pixels on a backdrop" (ADR 0076).

#### Scenario: A lossless file

- **WHEN** a file encoded without loss from a known picture sequence is decoded
- **THEN** every sample of every frame equals the sample of the source

#### Scenario: A stream stored out of presentation order

- **WHEN** an H.264 file with B-frames at 25 frames per second in a time base of 1/12,800 s is
  decoded
- **THEN** the timestamps of the frames are 0, 512, 1,024 and so on, each higher than the one
  before

#### Scenario: The picture size changes inside a stream

- **WHEN** the fourth picture of a stream is 16 by 8 pixels after three of 64 by 32
- **THEN** every frame is 64 by 32 pixels, and the notes count the later ones as enlarged

#### Scenario: The pixel format changes inside a stream

- **WHEN** a stream of 4:2:0 pictures goes on with 4:2:2 pictures
- **THEN** decoding ends with an error that says the pixel format changes from `yuv420p` to
  `yuv422p`

#### Scenario: The colour tags change inside a stream

- **WHEN** a ProRes stream tagged BT.709 goes on with pictures tagged BT.601
- **THEN** three frames are yielded and then an error that says the colour tags change from
  "primaries bt709, transfer function bt709, matrix bt709, range narrow" to
  "primaries smpte170m, transfer function smpte170m, matrix smpte170m, range narrow"

### Requirement: Pixel formats a frame can hold

The decoder SHALL read every pixel format whose samples are whole numbers of 8 to 16 bits with
the same depth for every component, as R'G'B', as Y'CbCr with 4:4:4, 4:2:2, 4:2:0, 4:1:1, 4:1:0 or 4:4:0 chroma, as
one grey component, or through a palette, in any plane order and byte order with constant component byte steps. It SHALL
refuse any other pixel format with an error that names the format and the reason.

#### Scenario: Lowest depth

- **WHEN** a file with the pixel format `yuv420p`, 8 bits per component, is decoded
- **THEN** the frames are 4:2:0 Y'CbCr at 8 bits

#### Scenario: Highest depth

- **WHEN** a file with the pixel format `rgb48le`, 16 bits per component, is decoded
- **THEN** the frames are R'G'B' at 16 bits

#### Scenario: Below the lowest depth

- **WHEN** a file with the pixel format `rgb565le`, 5 and 6 bits per component, is opened
- **THEN** opening fails with an error that names `rgb565le`

#### Scenario: Above the highest depth

- **WHEN** a pixel format with 17 bits per component is met
- **THEN** it is refused with an error that names the format

#### Scenario: A chroma layout a frame cannot hold

- **WHEN** a pixel-format descriptor requests chroma shifts of three horizontally, or two
  vertically without horizontal subsampling
- **THEN** opening fails with an error that names the format and the unsupported layout

#### Scenario: Additional chroma layouts

- **WHEN** a file with pixel format `yuv411p`, `yuv410p` or `yuv440p` is decoded
- **THEN** its stored luma and chroma samples reach the core unchanged in the matching layout

#### Scenario: Additional layouts at odd dimensions

- **WHEN** any of these layouts has a width and height of 5 pixels
- **THEN** the decoder reads the complete chroma planes including their partial edge blocks
- **AND** conversion maps each pixel to the sample of its block without interpolation

#### Scenario: Floating-point samples

- **WHEN** a file with the pixel format `gbrpf32le` is opened
- **THEN** opening fails with an error that names `gbrpf32le`

#### Scenario: A grey picture that states the identity matrix

- **WHEN** a grey APNG file, which states the identity matrix as PNG does, is decoded
- **THEN** the frames are R'G'B' with three equal components

#### Scenario: A grey video

- **WHEN** a grey FFV1 file is decoded
- **THEN** the frames are 4:2:0 Y'CbCr with neutral chroma

#### Scenario: Packed 4:1:1 needs non-uniform luma steps

- **WHEN** a file uses `uyyvyy411`, whose luma samples alternate byte steps inside each group
- **THEN** opening fails with an error naming the packing and its non-constant byte step

### Requirement: Stated colour tags

The decoder SHALL take each colour property a file states as stated and mark it as stated, but for
the full range of AVC-Intra and the files that the requirements "A container that states other
colours than its stream" and "A stream FFmpeg decodes with a parameter set it made up" refuse. It
SHALL refuse a file that states a value the analysis core has no counterpart for, with an error
that names the property and the value.

#### Scenario: A file that states all four properties

- **WHEN** a file tagged BT.2020 primaries, PQ transfer, BT.2020 non-constant matrix and narrow
  range is opened
- **THEN** the colour description holds those four values and all four are marked as stated

#### Scenario: Primaries without a counterpart

- **WHEN** a file tagged with the BT.470 System M primaries is opened
- **THEN** opening fails with an error that names the primaries and the tag `bt470m`

#### Scenario: A tag number without a name

- **WHEN** an MPEG-2 stream whose primaries tag is the number 200 is opened
- **THEN** opening fails with an error that names the primaries and the number 200

#### Scenario: Display P3 primaries with independently stated transfer and matrix

- **WHEN** the original FFV1 fixture tagged `smpte432`, BT.709 transfer, BT.709 matrix and narrow range is decoded
- **THEN** its one frame has `P3D65`, SDR video transfer, BT.709 matrix and narrow range, all marked as stated
- **AND** every sample equals the generated source
- **AND** BT.1886 photometry at 200 cd/m2 gives luminance 9407549 and 502775 units of 1/65536 cd/m2 at pixels 0 and 8 of the first row

#### Scenario: Unsupported matrices remain refused

- **WHEN** a Y'CbCr frame states the ICtCp matrix
- **THEN** the decoder refuses it by the name `ictcp`

#### Scenario: FCC with independent colour tags

- **WHEN** generated Y'CbCr files state FCC with BT.470BG primaries and SDR transfer in narrow range, or P3-D65 primaries and sRGB transfer in full range
- **THEN** each property is retained and marked as stated
- **AND** the decoder preserves every source sample
- **AND** conversion uses FCC weights 0.30, 0.59 and 0.11, not BT.601 weights

#### Scenario: Equal-depth YCgCo with stated primaries

- **WHEN** a planar file states matrix code 8, equal component bit depths and supported primaries
- **THEN** the decoder retains YCgCo, the primary set, transfer and range independently
- **AND** every decoded source sample is preserved
- **AND** conversion follows the equal-depth inverse in H.273 V4 section 8.3, equations 54 to 57

#### Scenario: Cinema-white P3 keeps its independent tags

- **WHEN** a generated SMPTE431 file states SDR, PQ or HLG transfer, a supported matrix and range
- **THEN** decoding preserves all four properties and every source sample
- **AND** the primary set is `Primaries::P3Cinema`, distinct from `Primaries::P3D65`
- **AND** HLG remains `Transfer::Hlg` even though analysis refuses that combination
- **AND** SMPTE431 implies neither gamma 2.6, 48 cd/m2, XYZ storage nor full range

### Requirement: A stated display gamma of 2.2 is a transfer function of its own

The decoder SHALL take transfer code 4 of ITU-T H.273 V4 (07/2024), 8.2, Table 3, an assumed
display gamma of 2.2, as content that states a display gamma of 2.2, and code 5, an assumed
display gamma of 2.8, as content that states a display gamma of 2.8, and mark the transfer
function as stated. A PNG whose `gAMA` chunk FFmpeg turns into code 4 or 5 states its gamma
instead. Both are interpretations, recorded in ADR 0332, ADR 0433 and ADR 0441.

#### Scenario: A file with transfer code 4

- **WHEN** a PNG stream whose pictures state transfer code 4 in a `cICP` chunk is opened
- **THEN** the colour description holds a stated display gamma of 2.2, R'G'B' and full range
- **AND** the transfer function is marked as stated

#### Scenario: A PNG with a `gAMA` chunk of 1 / 2.2 alone

- **WHEN** an animated PNG whose only colour chunk is a `gAMA` chunk of 45,455 is opened
- **THEN** the colour description holds a PNG that states a gamma of 0.45455, not a stated
  display gamma of 2.2
- **AND** the transfer function is marked as stated

#### Scenario: A file with transfer code 5

- **WHEN** a frame states transfer code 5
- **THEN** the colour description holds a stated display gamma of 2.8
- **AND** the report names the transfer function `bt470bg`

### Requirement: A PNG with more than one `gAMA` chunk

A PNG picture, or the first frame of an animated PNG, with more than one `gAMA` chunk before its
picture data MUST end with an error that the decoder does not read the file, whatever transfer
tag its frames carry. ADR 0346 records this interpretation.

#### Scenario: Two `gAMA` chunks

- **WHEN** an animated PNG has a `gAMA` chunk with the value 55,556 and then one with 45,455
  before its picture data
- **THEN** decoding ends with the reason "the PNG has more than one gAMA chunk before its
  picture data", and no frame is yielded

### Requirement: A `gAMA` chunk that is not four bytes long

A PNG picture, or the first frame of an animated PNG, whose `gAMA` chunk before its picture data
is not four bytes long MUST end with an error that the decoder does not read the file, whatever
transfer tag its frames carry. ADR 0346 records this interpretation.

#### Scenario: A chunk of five bytes

- **WHEN** an animated PNG has a `gAMA` chunk that holds 45,455 and one byte more
- **THEN** decoding ends with the reason "the gAMA chunk of the PNG holds 5 bytes, where a gamma
  takes 4", and no frame is yielded

#### Scenario: A chunk of three bytes

- **WHEN** an animated PNG has a `gAMA` chunk of three bytes
- **THEN** there is no verdict, and the reason says that the chunk holds 3 bytes

#### Scenario: A chunk of four bytes

- **WHEN** an animated PNG whose only colour chunk is a `gAMA` chunk of four bytes with the
  value 45,455, before its picture data, is analysed
- **THEN** the report names the transfer function `png-gamma-0.45455`

### Requirement: Missing colour tags

Except for absent primaries with FCC or YCgCo, absent transfer with matrix 10, and an absent
transfer tag on a PNG that states a gamma, the decoder SHALL fill missing properties and mark
them unstated. In a video, Y'CbCr defaults to SDR video, narrow range, BT.709 matrix above 576 lines
and BT.601 otherwise. R'G'B', and every animated image, defaults to sRGB and full range, with the
BT.601 matrix for Y'CbCr. See ADRs 0042, 0075, 0279, 0346 and 0562.

#### Scenario: Untagged Y'CbCr of 576 lines

- **WHEN** a Y'CbCr file of 576 lines without colour tags is opened
- **THEN** the colour description is the BT.601 matrix, the 625-line primaries, SDR video and
  narrow range, and none of the four is marked as stated

#### Scenario: Untagged Y'CbCr of 577 lines

- **WHEN** a Y'CbCr file of 577 lines without colour tags is opened
- **THEN** the colour description is the BT.709 matrix and primaries, SDR video and narrow range

#### Scenario: Untagged R'G'B'

- **WHEN** an R'G'B' file without colour tags is opened
- **THEN** the colour description is sRGB primaries and transfer in full range, and the matrix is
  marked as stated

#### Scenario: An animated image without colour tags

- **WHEN** an animated lossy WebP, an animated lossless WebP or an AVIF image sequence without colour
  tags changes ten times a second between black and a grey at 0.361 of the range
- **THEN** its frames have the sRGB primaries and transfer function, and every rule set gives a fail
- **AND** the report lists both properties as filled in by the rule for animated images

### Requirement: FCC and YCgCo need stated primaries

The decoder MUST refuse FCC content that states no primaries rather than infer an unsupported
historical primary set or substitute BT.601. It MUST refuse YCgCo content that states no supported
primaries, because its matrix alone supplies no primary set. ADR 0260 and ADR 0275 narrow the
interpretation of ADR 0075 for these cases.

#### Scenario: FCC without primaries

- **WHEN** a generated FCC file states no primaries
- **THEN** opening fails with an error naming the absent primaries
- **AND** no frame is yielded

#### Scenario: YCgCo without primaries

- **WHEN** a YCgCo file states no primaries
- **THEN** opening fails with an error naming the absent primaries and yields no frame

### Requirement: Transparent pixels on a backdrop

The decoder SHALL mix every sample of a picture that has opacity with a backdrop, in code values,
weighted by the opacity and rounded to the nearest whole number, and SHALL count the frames that
had a pixel below full opacity. The backdrop SHALL be white unless the caller asks for black.
This is an interpretation, settled in
`docs/adr/0076-transparent-pictures-are-put-on-a-white-backdrop.md`. A picture whose colours are
already multiplied by the opacity SHALL be refused.

#### Scenario: A fully transparent pixel on the white backdrop

- **WHEN** an 8-bit full-range R'G'B' picture with a fully transparent pixel is decoded
- **THEN** that pixel is 255, 255, 255

#### Scenario: The black backdrop

- **WHEN** the same picture is decoded with the black backdrop
- **THEN** that pixel is 0, 0, 0, and an opaque pixel keeps its colour

#### Scenario: A half-opaque sample

- **WHEN** an 8-bit sample of 100 with an opacity of 128 of 255 is mixed with white
- **THEN** the result is 177

#### Scenario: Narrow range

- **WHEN** an 8-bit narrow-range Y'CbCr picture with a fully transparent pixel is decoded
- **THEN** that pixel is 235, 128, 128 on the white backdrop and 16, 128, 128 on the black one

### Requirement: Timestamps in whole ticks that rise

The decoder SHALL give each frame the timestamp the file stores, as a whole number of ticks of
one time base. A timestamp that is not higher than the one before and gets no place by its
decoding time, or that does not fit the integer type, SHALL end decoding with an error.

#### Scenario: A variable frame rate

- **WHEN** a file with a time base of 1/1,000 s stores the times 0, 40, 120, 160 and 400 ms
- **THEN** the frames have exactly those times

#### Scenario: A time that does not rise

- **WHEN** a frame of a Matroska file has the same time as the frame before it
- **THEN** decoding ends with an error that gives both times

#### Scenario: A gap

- **WHEN** an MP4 file at 25 frames per second stores 28,800 and then 64,800
- **THEN** the frames have exactly those times

### Requirement: Frame times a coarse time base rounded

When a file states a frame rate whose frame duration is at least two ticks of the stream's time
base and not a whole number of them, the decoder SHALL use a finer time base that holds both, and
SHALL move a stored time that is less than one stream tick away from the frame grid onto the
grid, unless the frame before has that grid point. This is an interpretation, settled in
`docs/adr/0077-frame-times-are-exact-also-when-the-container-rounds-them.md`.

#### Scenario: Millisecond time base at 30,000/1,001 frames per second

- **WHEN** a Matroska file with a time base of 1/1,000 s and a frame rate of 30,000/1,001 stores
  the times 0, 33, 67 and 100 ms
- **THEN** the frames have the times 0, 1,001, 2,002 and 3,003 in a time base of 1/30,000 s

#### Scenario: A stored time less than one stream tick from the grid

- **WHEN** such a file stores 34 ms for its second frame, 19 ticks of 1/30,000 s from the grid
- **THEN** the frame has the time 1,001

#### Scenario: Two stored times at one grid point

- **WHEN** such a file stores 33 ms and then 34 ms, both less than 1 ms from the grid point 1,001
- **THEN** the two frames have the times 1,001 and 1,020

#### Scenario: The same stored time twice at one grid point

- **WHEN** such a file stores 33 ms for two frames in a row
- **THEN** decoding ends at the second with an error that gives the time 1,001 twice

#### Scenario: A stored time exactly one stream tick from the grid

- **WHEN** such a file stores 1,000 ms where the grid has 1,001 ms
- **THEN** the frame has the time 30,000, as stored

#### Scenario: A frame duration just above two stream ticks

- **WHEN** the time base is 1/1,000 s and the frame duration is 2.002 ms
- **THEN** the frames get a time base of 1/500,000 s

#### Scenario: A frame duration just below two stream ticks

- **WHEN** the time base is 1/1,000 s and the frame duration is 1.998 ms
- **THEN** the frames keep the time base of 1/1,000 s and their stored times

### Requirement: Frames without a stored time

A frame without a stored time SHALL start where the frame before it ends, and the first frame at
0. The decoder SHALL count such frames. A frame whose time cannot be worked out SHALL end decoding
with an error.

#### Scenario: A stream without timestamps

- **WHEN** a bare H.264 stream of 9 frames at 25 frames per second is decoded
- **THEN** the frames are 1/25 s apart, starting at 0, and 9 estimated timestamps are counted

#### Scenario: A file with timestamps

- **WHEN** an MP4 file that stores a time for every frame is decoded
- **THEN** no estimated timestamp is counted

### Requirement: Animated images repeat

The decoder SHALL treat a GIF, an APNG, an animated WebP or an AVIF sequence with two or more
frames as a loop: after the last frame it SHALL yield the frames again, with timestamps that
continue, and SHALL count the repeated passes. A video file and a file with a single picture
SHALL be yielded once. This is an interpretation, settled in
`docs/adr/0078-animated-images-are-analysed-as-loops.md`.

#### Scenario: Two or more frames

- **WHEN** a GIF, an APNG, an animated WebP and an AVIF sequence of three frames each are decoded
  with a loop tail as long as one pass
- **THEN** each yields six frames, the last three equal to the first three and one pass later

#### Scenario: A single picture

- **WHEN** a GIF with one frame is decoded
- **THEN** one frame is yielded and no repeated pass is counted

#### Scenario: A video file

- **WHEN** an MP4 file of 9 frames is decoded
- **THEN** 9 frames are yielded

### Requirement: The loop tail ends the repetition

The decoder SHALL stop a looping image before the first frame that would start at or after the
end of the first pass plus the loop tail. The loop tail SHALL be 5 seconds unless the caller sets
another.

#### Scenario: A GIF of 0.3 seconds

- **WHEN** a GIF of three frames, each 0.1 s long, is decoded
- **THEN** 53 frames are yielded, the last one at 5.2 s
- **AND** no frame starts at 5.3 s, the end of the first pass plus 5 seconds
- **AND** 17 repeated passes are counted

#### Scenario: A loop tail of one second

- **WHEN** an APNG of three frames, each 0.1 s long, is decoded with a loop tail of 1 s
- **THEN** 13 frames are yielded, the last one at 1.2 s

### Requirement: Short frame delays of an animated image last 100 ms

The decoder SHALL give a frame of an animated image 100 ms where its delay is above 0 and under
11 ms in a GIF, an APNG or an animated WebP, or above 0 and at most 10 ms in an AVIF sequence, as
Chromium, Firefox and Safari all show it. Every later frame of the pass SHALL start later by what
the frames before it gained, and the decoder SHALL count these frames of the first pass. Why:
`docs/adr/0224-a-looping-image-shows-a-short-frame-delay-for-100-ms-as-browsers-do.md`.

#### Scenario: Frames of 10 ms

- **WHEN** a GIF, an APNG, an animated WebP and an AVIF sequence of three frames of 10 ms each
  are decoded once
- **THEN** each yields frames at 0, 100 and 200 ms, and 3 lengthened delays are counted

#### Scenario: Frames of 20 ms and of 100 ms

- **WHEN** the same four formats with frames of 20 ms, and with frames of 100 ms, are decoded once
- **THEN** the frames keep the times the files state, and no lengthened delay is counted

#### Scenario: Delays just under and on the limit

- **WHEN** an APNG of 10.5 ms frames, an APNG and an animated WebP of 11 ms frames, and an AVIF
  sequence of 10.01 ms frames are decoded once
- **THEN** the frames of 10.5 ms last 100 ms, and the others keep the times the files state

#### Scenario: Frames of 1/10,000 s in an AVIF sequence

- **WHEN** an AVIF sequence of three frames of 1/10,000 s each is decoded
- **THEN** 53 frames are yielded at 0, 100 ... 5,200 ms, and 17 repeated passes are counted

### Requirement: A delay of 0 lasts 100 ms

The decoder SHALL give a frame of a GIF, an APNG or an animated WebP that states a delay of 0 the
100 ms browsers show, and SHALL count it with the lengthened delays. Why:
`docs/adr/0224-a-looping-image-shows-a-short-frame-delay-for-100-ms-as-browsers-do.md`.

#### Scenario: Frames that state a delay of 0

- **WHEN** a GIF and an animated WebP of three frames that each state a delay of 0 are decoded
  once
- **THEN** each yields frames at 0, 100 and 200 ms, and 3 lengthened delays are counted

### Requirement: A GIF image without a graphic control extension lasts 100 ms

The decoder SHALL give a GIF image without a graphic control extension before it the delay of 0
that browsers read, which lasts 100 ms, and SHALL count it with the lengthened delays, where
FFmpeg splits the file into one frame per image. Why:
`docs/adr/0227-a-gif-frame-without-a-graphic-control-extension-lasts-100-ms.md`.

#### Scenario: The second of three frames of 500 ms has no extension

- **WHEN** a GIF of three frames that state 500 ms, without the extension before the second
  image, is decoded
- **THEN** its frames start at 0, 500 and 600 ms, the second pass at 1,100 ms, and 1 lengthened
  delay is counted

#### Scenario: A GIF that FFmpeg may split otherwise keeps FFmpeg's times

- **WHEN** a GIF has an image without an extension, and also one of these: a graphic control
  extension shorter than 4 bytes or with a second block, a second image before its first
  extension, a byte that is no block, or bytes after its trailer
- **THEN** its frames keep the times FFmpeg reads

### Requirement: A longer GIF graphic control extension states its delay in its first 4 bytes

The decoder SHALL read the delay of a GIF graphic control extension longer than 4 bytes from its
first 4, as Firefox and FFmpeg read it. Why:
`docs/adr/0227-a-gif-frame-without-a-graphic-control-extension-lasts-100-ms.md`.

#### Scenario: An extension of 6 bytes that states a delay of 0

- **WHEN** a GIF image follows a graphic control extension of 6 bytes whose delay is 0
- **THEN** the image counts as a delay of 0

### Requirement: A loop takes at most 1,000 passes

The decoder SHALL end with an error that names the short frame delays and the loop tail where
the loop tail after the first pass of an animated image would take more than 1,000 passes. Why:
`docs/adr/0224-a-looping-image-shows-a-short-frame-delay-for-100-ms-as-browsers-do.md`.

#### Scenario: A tail of 1,000 passes

- **WHEN** a GIF of three frames of 0.1 s each is decoded with a loop tail of 300 s
- **THEN** every frame is yielded and 1,000 repeated passes are counted

#### Scenario: A tail of more than 1,000 passes

- **WHEN** the same GIF is decoded with a loop tail of 301 s
- **THEN** the three frames of the first pass are yielded, then decoding ends with the error

### Requirement: Damage is an error

The decoder SHALL end with an error, and SHALL never end as if the video were complete, when a
packet or a frame is marked as corrupt, when the index places a frame beyond the end of the file,
when a call into the decoding library fails, or when that library logs an error that no other
requirement excepts. The error SHALL name the frame at which it surfaced, counted from 1, and,
when known, the byte offset of the last packet read, which is the damaged packet or one shortly
after it.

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

### Requirement: Damage inside an AV1 tile

The decoder SHALL decode AV1 in strict mode, so that the decoding library checks the bits after
the last symbol of each tile and ends the decoding with an error where they are wrong. Why:
`docs/adr/0202-av1-is-decoded-in-strict-mode-and-other-codecs-can-hide-damage.md`.

#### Scenario: A changed byte inside an AV1 tile

- **WHEN** one byte inside the second frame of an AV1 file is changed, so that the tile decodes
  to another picture
- **THEN** decoding ends with an error after the first frame

### Requirement: A frame number an H.264 stream skips

The decoder SHALL follow H.264 frame numbers with parameter sets it reads itself, which the
decoding library can read otherwise (ADRs 0085, 0258, 0317). It SHALL reject a non-IDR picture
whose number is neither the last reference frame's, 0 once a frame marks all before it unused,
nor the next. It SHALL pass over sequences permitting gaps and redundant slices with the number
before them. A slice without readable sets SHALL clear the count silently. Changed number
properties SHALL restart it.

#### Scenario: A frame missing from an MP4 file

- **WHEN** an MP4 file holds an H.264 stream of 9 frames that each depend on the one before, and
  the fifth was never written
- **THEN** decoding ends with an error that says the stream goes from frame number 3 to 5

#### Scenario: A frame missing from a bare stream

- **WHEN** the same stream is decoded without a container
- **THEN** decoding ends with the same error

#### Scenario: A frame missing between frames nothing depends on

- **WHEN** a stream of 9 frames holds two frames nothing depends on after each frame that others
  depend on, and its third frame that others depend on was never written
- **THEN** decoding ends with an error that says the stream goes from frame number 1 to 3

#### Scenario: A stream that starts without an IDR picture

- **WHEN** an H.264 stream holds the last 5 frames of a longer stream and starts at a key frame
  that is no IDR picture
- **THEN** 5 frames are yielded and no error

#### Scenario: A frame missing from a stream that starts without an IDR picture

- **WHEN** that stream is decoded without its third packet
- **THEN** decoding ends with an error that says the stream goes from frame number 5 to 7

#### Scenario: Parameter sets that change in the middle of a file

- **WHEN** an FLV file of 10 frames states new parameter sets for its second half, with frame
  numbers of four bits where the first half has five
- **THEN** 10 frames are yielded and no error

#### Scenario: A frame missing after the parameter sets changed

- **WHEN** that file is written without the third frame of its second half
- **THEN** decoding ends with an error that says the stream goes from frame number 1 to 3

#### Scenario: A frame missing where the numbers wrap around

- **WHEN** a stream with frame numbers of four bits lacks the frame with the number 15, and another one lacks the frame
  with the number 0 after it
- **THEN** decoding ends with an error that says the stream goes from frame number 14 to 0, and from 15 to 1

#### Scenario: Frames missing after a picture that starts the numbers again

- **WHEN** a picture with the number 5 marks every earlier picture as unused, and the next picture has the number 6
- **THEN** decoding ends with an error that says the stream goes from frame number 0 to 6

#### Scenario: A whole stream that starts the numbers again

- **WHEN** a picture with the number 5 marks every earlier picture as unused, and the next picture has the number 1
- **THEN** every frame is yielded and no error

#### Scenario: A redundant slice of a picture that starts the numbers again

- **WHEN** that picture also has a slice of a redundant picture, which states the number 5 again
- **THEN** every frame is yielded and no error

#### Scenario: A redundant slice without its picture

- **WHEN** a picture with the number 5 is followed by a slice of a redundant picture with the number 6
- **THEN** decoding ends with an error that says the picture with the number 6 is missing

### Requirement: H.264 picture parameter sets retain sequence descriptions

Each picture parameter set SHALL retain the readable sequence description resolved when parsed,
independently of later changes to that sequence number. A newly read picture set SHALL resolve
the current description. An unbound picture set SHALL NOT bind to a sequence that arrives later
unless the picture set is read again. ADR 0258 preserves the remaining validation policy; ADR 0265 governs count resets.

#### Scenario: An existing picture set retains four-bit frame numbers

- **WHEN** PPS 0 binds SPS 0 with four-bit frame numbers, then SPS 0 is replaced with an
  eight-bit description without repeating PPS 0
- **THEN** consecutive four-bit slice numbers 0, 1 and 2 are read without a gap
- **AND** a later slice numbered 4 reports a gap from 2 to 4

#### Scenario: A replacement picture set uses the new description

- **WHEN** PPS 0 is read again after that SPS replacement
- **THEN** eight-bit numbers 17, 18 and 19 are read without a gap
- **AND** a later slice numbered 21 reports a gap from 19 to 21

#### Scenario: Picture-set identifiers retain independent bindings

- **WHEN** PPS 0 retains four-bit SPS 0, PPS 1 binds six-bit SPS 1, and PPS 2 binds the
  replacement eight-bit SPS 0
- **THEN** each slice is read with its named PPS's retained description

#### Scenario: A different sequence identifier still resets the count

- **WHEN** a PPS switches between two SPS identifiers with different frame-number widths
- **THEN** the count restarts when a slice selects the new description
- **AND** a subsequent gap within the new count is still reported

#### Scenario: An initially unreadable sequence does not bind later

- **WHEN** a PPS is read without its sequence description and that sequence arrives later
- **THEN** slices naming that unbound PPS are passed over by the frame-number check
- **AND** reading the PPS again binds the now-readable sequence for subsequent gap checks

#### Scenario: An unreadable SPS replacement leaves an existing binding intact

- **WHEN** an existing PPS has a readable sequence and that SPS number is replaced by a
  description the reader cannot use
- **THEN** the existing PPS retains its readable description and still detects a subsequent gap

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

### Requirement: A hole in display order near the end of a stream that states no length

The decoder SHALL note that a file states no length: an elementary stream, an MPEG transport or
program stream, a raw DV file, or an AVI, IVF, FLV, ASF or animated WebP file whose writer left it out. For an
H.264, HEVC or MPEG video stream of such a file decoded to its end, it SHALL also note how many
pictures a hole in display order near the end leaves out, where its steps are even everywhere
else. ADR 0217 and ADR 0222 in `docs/adr/` say why.

#### Scenario: A stream cut after a picture shown later

- **WHEN** an H.264, HEVC or MPEG-2 elementary stream with B pictures is cut after a picture
  coded ahead of two pictures shown before it
- **THEN** the decoder yields the pictures before the cut and no error, and notes that the hole
  leaves out 2 pictures

#### Scenario: A complete stream with B pictures

- **WHEN** the same streams are decoded whole
- **THEN** the decoder notes that the file states no length, and no hole

#### Scenario: A raw DV file

- **WHEN** a raw DV file is decoded
- **THEN** the decoder notes that the file states no length

#### Scenario: A format that states its length

- **WHEN** an MP4 or Matroska file is decoded
- **THEN** the decoder notes nothing about its length

#### Scenario: A complete Ogg file, whose last page ends the stream

- **WHEN** an Ogg file is decoded
- **THEN** the decoder notes nothing about its length

### Requirement: Packets without data

The decoder SHALL leave out a packet of a Theora stream that holds no data and SHALL count it.
Such a packet stands for a repeat of the frame before, which stays on screen until the time of
the next frame. A packet without data in a stream of any other codec has no meaning, and the
decoder SHALL end with an error at it.

#### Scenario: A Theora file that repeats its first frame

- **WHEN** an Ogg file whose second and third packet hold no data is decoded
- **THEN** one frame is yielded and two packets without data are counted

#### Scenario: A raw video file with a packet without data

- **WHEN** a NUT file of raw video stores its third frame with a size of 0
- **THEN** decoding ends with an error that says the container gives a packet without data

### Requirement: Only containers that hold their own video

The decoder SHALL open only local files in the containers of its list, and SHALL refuse a file
that names other files to read, such as a playlist or a concatenation script. The decoder SHALL
give its caller the list.

#### Scenario: A concatenation script

- **WHEN** a text file that lists another video file for playback is opened
- **THEN** opening fails and the other file is not read

#### Scenario: Every container of the list

- **WHEN** a file in each container of the list is decoded
- **THEN** each reports that container and yields all its frames

#### Scenario: A still picture

- **WHEN** a PNG, a JPEG or a WebP file with one picture is decoded
- **THEN** one frame is yielded and the file is not reported as an animated image

### Requirement: DV in raw DV, MOV and AVI

The decoder SHALL read DV25 in 4:2:0 from a raw DV file, from MOV and from AVI, DV25 NTSC in 4:1:1
from a raw DV file, and DVCPRO50 in 4:2:2 and DVCPRO HD at 1280 by 1080 in 4:2:2 from MOV and from
AVI.

#### Scenario: The DV formats in each container

- **WHEN** a frame of DV25 PAL is decoded from a raw DV, a MOV or an AVI file, or a frame of
  DVCPRO50 or of DVCPRO HD 1080 from a MOV or an AVI file
- **THEN** the file reports its container, the codec `dvvideo`, its pixel format and its size, and
  yields its frame

#### Scenario: DV25 NTSC in a raw DV file

- **WHEN** a frame of DV25 NTSC is decoded from a raw DV file
- **THEN** the file reports the container `dv`, the codec `dvvideo`, the pixel format `yuv411p`
  and the size of 720 by 480 pixels, and yields its frame

### Requirement: One video stream

The decoder SHALL decode one video stream: the one the caller names by its index, or else the one
the decoding library prefers. A picture attached to a file, such as cover art, SHALL never be
decoded as video: when the library prefers one, the first video stream of the file is decoded.

#### Scenario: Two video streams

- **WHEN** a file with two video streams, the second marked as default, is opened without naming
  a stream
- **THEN** the second stream is decoded and the file is reported to have two video streams

#### Scenario: A named stream

- **WHEN** the same file is opened with stream 0 named
- **THEN** the first stream is decoded

#### Scenario: An index that is no video stream

- **WHEN** the same file is opened with stream 2 named
- **THEN** opening fails with an error that says stream 2 is not a video stream

#### Scenario: An audio file with cover art

- **WHEN** an M4A file whose only picture is its cover art is opened
- **THEN** opening fails with an error that says the file has no video stream

#### Scenario: Cover art the library prefers to the video

- **WHEN** the library's pick is an attached picture and streams 0 and 2 are video streams
- **THEN** stream 0 is decoded

### Requirement: The picture is stretched to square pixels and turned as the file asks, not resampled or de-interlaced

`VideoFile` SHALL yield the frames as stored. `PresentedVideo` SHALL make each frame's pixels
square by repeating whole stored columns or rows, then turn and mirror it as the display matrix
asks, from the container or the pictures. Neither SHALL resample a frame. `VideoFile` SHALL
yield interlaced frames as stored, with the field order of the first frame in the frame format,
and SHALL count later frames whose field order differs. This is an interpretation, recorded in ADR 0365 and ADR 0436.

#### Scenario: A rotated file with non-square pixels

- **WHEN** a file of 16 by 8 pixels whose display matrix asks for a counter-clockwise turn of 90
  degrees and that states a pixel shape of 4:3 is opened
- **THEN** the display matrix is reported as a transpose with the columns reversed, and the pixel
  shape as 4:3
- **AND** the stored frames are 16 by 8 pixels
- **AND** `PresentedVideo` yields frames of 8 by 21 pixels, in which the stored columns 1, 5, 8,
  11 and 14 are shown twice and every sample is a stored one

#### Scenario: Each turn and mirror stated in the pictures

- **WHEN** a file of 16 by 8 pixels in 4:4:4 whose H.264 stream states a turn by 90, 180 or 270
  degrees, or a turn by 0 or 90 degrees with a horizontal or a vertical mirror, in a display
  orientation message of its first picture is decoded
- **THEN** each frame `PresentedVideo` yields has the format and the samples of the frame the
  `ffmpeg` program 9.0.2 shows for the container's display matrix that turns and mirrors the same
  way

#### Scenario: A pixel shape that only a PNG header states

- **WHEN** an APNG file of 16 by 16 pixels whose pHYs chunk states pixels that are not square is
  opened
- **THEN** the pixel shape is reported as absent and as stated only in a picture header
- **AND** `PresentedVideo` yields frames of 16 by 16 pixels

#### Scenario: A pixel shape that stretches the picture more than 4 times

- **WHEN** a file of 16 by 16 pixels of 5:1 is opened
- **THEN** the pixel shape is reported as 5:1
- **AND** `PresentedVideo` yields frames of 16 by 16 pixels

#### Scenario: Interlaced video

- **WHEN** an interlaced MPEG-2 file with the top field first is decoded
- **THEN** the field order of the frame format is top field first

#### Scenario: The field order changes inside a stream

- **WHEN** three frames with the top field first are followed by three with the bottom field
  first
- **THEN** six frames are yielded and three frames with another field order are counted

### Requirement: The same frames on every platform

The decoder SHALL produce the same code values and timestamps from the same file on Linux, macOS
and Windows, on x86-64 and ARM64, whatever the number of processors.

#### Scenario: The pinned digests

- **WHEN** the decoder fixtures are decoded on any supported platform
- **THEN** the SHA3-256 digest of each fixture's frames equals the value pinned in the repository

### Requirement: A frame time that does not rise takes its decoding time one frame on

When a stored timestamp does not rise and the stated frame rate has a whole number of ticks per
frame, the decoder SHALL place the frame one frame after the frame before if its decoding time is
there, or, when both frames store the same timestamp, between the two. Except after a placed
repeat, the next stored time SHALL be one frame later, or decoding SHALL end with an error.
Interpretation:
`docs/adr/0168-the-frame-after-a-placed-repeated-time-may-take-its-decoding-time-too.md`.

#### Scenario: A time that steps back after a key frame

- **WHEN** an MP4 file at 25 frames per second in ticks of 1/90,000 s stores 0, 3,600 and 7,200
  for its first frames, then 0 for a frame whose decoding time is 10,800, then 14,400
- **THEN** that frame has the time 10,800

#### Scenario: A repeated time with a decoding time one tick later

- **WHEN** after the same first three frames a frame stores 7,200 again, with a decoding time of
  7,201, and the frame after it stores 14,400
- **THEN** that frame has the time 10,800

#### Scenario: A decoding time one tick short of one frame later

- **WHEN** that frame's decoding time is 10,799 instead
- **THEN** that frame has the time 10,800

#### Scenario: A repeated time with the decoding time of the frame before

- **WHEN** that frame's decoding time is 7,200 instead
- **THEN** decoding ends at that frame with an error that gives the times 7,200 and 7,200 and says
  when the frame is shown is unclear

#### Scenario: A decoding time one tick past one frame later

- **WHEN** that frame's decoding time is 10,801 instead
- **THEN** decoding ends at that frame with the same error

#### Scenario: A repeat of a time the frame before does not store

- **WHEN** after the frames at 0 and 3,600 a frame has no timestamp of its own and gets 7,200 from
  FFmpeg, and the next frame stores 7,200 with a decoding time of 7,201
- **THEN** decoding ends at that frame with an error that gives the times 7,200 and 7,200

#### Scenario: A time that steps back with a decoding time one tick short of one frame later

- **WHEN** after the same first three frames a frame stores 3,600, with a decoding time of 10,799
- **THEN** decoding ends at that frame with an error that gives the times 7,200 and 3,600

#### Scenario: The frame after a placed one

- **WHEN** the frame after a frame placed at 10,800 stores 14,401
- **THEN** decoding ends at that frame with an error that gives the times 10,800 and 14,401

#### Scenario: The frame after a placed one has no timestamp

- **WHEN** the frame after a frame placed at 10,800 has no timestamp of its own
- **THEN** decoding ends at that frame with an error that gives the time 10,800 and says the frame
  has no timestamp to confirm it

### Requirement: Frames placed by their decoding time are counted

The decoder SHALL count the frames it places one frame after the frame before by their decoding
times and give the times of the first and the last of them.

#### Scenario: Two placed frames

- **WHEN** an MP4 file at 25 frames per second in ticks of 1/90,000 s has two frames after key
  frames that step back, at 10,800 and 43,200 by their decoding times
- **THEN** the decoder counts 2 placed frames, between 10,800 and 43,200

#### Scenario: A step back and a repeated time

- **WHEN** an MP4 file at 25 frames per second in ticks of 1/90,000 s has a frame that steps back
  with a decoding time of 10,800, and a frame that repeats the stored time 25,200 of the frame
  before with a decoding time of 25,201, followed by a frame at 32,400
- **THEN** the decoder counts 2 placed frames, between 10,800 and 28,800

#### Scenario: A repeated time and the frame after it

- **WHEN** an MP4 file at 25 frames per second in ticks of 1/90,000 s has a frame that repeats the
  stored time 25,200 of the frame before with a decoding time of 25,201, then a frame that stores
  28,800 with a decoding time of 32,400, then a frame at 36,000
- **THEN** the decoder counts 2 placed frames, between 28,800 and 32,400

#### Scenario: No placed frame

- **WHEN** an MP4 file at 25 frames per second stores 28,800 and then 64,800
- **THEN** the decoder counts no placed frame

### Requirement: Animated PNG delays at their stored fraction

The decoder SHALL give the frames of an APNG file the times its delays state, as FFmpeg takes
each delay, in a time base that holds every delay exactly, before a short delay is lengthened to
the 100 ms a browser shows. It SHALL end decoding with an error when FFmpeg's rounded time for a
frame is not the one the stated delays round to. This is settled in
`docs/adr/0170-animated-png-delays-reach-the-analysis-at-their-stored-fraction.md`.

#### Scenario: Delays of 1/30 s

- **WHEN** an APNG file of 31 frames with a delay of 1/30 s each is decoded once
- **THEN** the frames are in a time base of 1/30 s at 0, 1 ... 30 ticks, and the last ends at 31

#### Scenario: Delays FFmpeg reads exactly

- **WHEN** an APNG file of three frames with a delay of 1/10 s each is decoded
- **THEN** the frames keep FFmpeg's time base of 1/100,000 s

#### Scenario: A zero delay

- **WHEN** a frame states a delay of 0 s
- **THEN** it lasts 1/10 s, as browsers show it

#### Scenario: Delays of 1/46,337 s and 1/46,327 s

- **WHEN** the frames state delays of 1/46,337 s and 1/46,327 s, whose least common multiple is
  just below 2^31
- **THEN** the delays are held exactly in a time base of 1/2,146,654,199 s

### Requirement: Animated PNG delays no 32-bit time base holds

When no time base that fits 32 bits holds every delay of an APNG file, the decoder SHALL keep
FFmpeg's times and count the frames whose delay FFmpeg rounded.

#### Scenario: Delays of 1/65,521 s and 1/65,519 s

- **WHEN** the frames state delays of 1/65,521 s and 1/65,519 s
- **THEN** they keep FFmpeg's rounded times, and 2 rounded delays are counted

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

### Requirement: The frame after a placed repeat takes its decoding time too

When the frame before was placed one frame on because it stores the same timestamp as the frame
before it, the decoder SHALL place a frame that stores that place or an earlier time one frame
after it, if its decoding time is exactly there. The stored time after these two frames SHALL be
one frame later, or decoding SHALL end with an error. A third frame in a row SHALL NOT be placed.
Interpretation:
`docs/adr/0168-the-frame-after-a-placed-repeated-time-may-take-its-decoding-time-too.md`.

#### Scenario: A frame after a placed repeat that stores the repeat's place

- **WHEN** an MP4 file at 25 frames per second in ticks of 1/90,000 s stores 0, 3,600 and 7,200
  for its first frames, then 7,200 again with a decoding time of 7,201, then 10,800 with a
  decoding time of 14,400, then 18,000
- **THEN** the repeat has the time 10,800 and the frame after it the time 14,400

#### Scenario: A frame after a placed repeat with a decoding time one tick past one frame later

- **WHEN** the frame after the repeat has a decoding time of 14,401 instead
- **THEN** decoding ends at that frame with an error that gives the times 10,800 and 10,800

#### Scenario: A frame after a placed repeat with a decoding time one tick short of one frame later

- **WHEN** the frame after the repeat has a decoding time of 14,399 instead
- **THEN** decoding ends at that frame with the same error

#### Scenario: A frame after a placed repeat that stores one tick after the repeat's place

- **WHEN** the frame after the repeat stores 10,801 instead, with the same decoding time
- **THEN** decoding ends at that frame with an error that gives the times 10,800 and 10,801

#### Scenario: A third frame in a row

- **WHEN** the frame after the two placed frames stores 14,400, with a decoding time of 18,000
- **THEN** decoding ends at that frame with an error that gives the times 14,400 and 14,400

#### Scenario: A frame after a placed step back

- **WHEN** after the same first three frames a frame stores 0, with a decoding time of 10,800, and
  the frame after it stores 10,800, with a decoding time of 14,400
- **THEN** decoding ends at the frame after it with an error that gives the times 10,800 and
  10,800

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

### Requirement: FFmpeg finds the start codes the decoder read

The decoder SHALL compare the start codes it read in each packet of an MPEG-1 or MPEG-2 video
stream with the ones FFmpeg's decoder reports for that packet, before it yields the next frame.
It SHALL end with an error when they differ or FFmpeg reports none, and the error SHALL name the
packet's place in the file when the container gives one. Why:
`docs/adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md`.

#### Scenario: A start code in the data of a slice

- **WHEN** the first slice of a picture holds a coefficient escape with the level 0 whose bits
  form the start code of a second slice, which FFmpeg reads as coefficients
- **THEN** decoding ends with an error that calls the file damaged, at the byte of that packet
  and before a frame of it is yielded, because FFmpeg refuses the level 0 before the start codes
  are compared

#### Scenario: A stream FFmpeg and the decoder read alike

- **WHEN** an MPEG-2 stream comes from FFmpeg's encoder
- **THEN** every frame is yielded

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

### Requirement: B pictures before the second reference picture of a stream

The decoder SHALL check the vectors of each B picture it decodes before the second I or P picture
of an MPEG-1 or MPEG-2 stream in a group marked closed, shown or not. It SHALL end with damage when
one predicts from the picture before the group, refuse them when it cannot read their vectors, else
yield them, and only an edit list leaves them out (ADR 0299, 0308). It SHALL leave such B pictures
of an open group out and count them, an interpretation of ADR 0186 and 0198.

#### Scenario: An open group at the start

- **WHEN** a stream of 6 pictures starts with an open group that stores the pictures I1 B0 P3 B2
- **THEN** 5 frames of its 6 pictures are yielded, and 1 B picture is counted as left out

#### Scenario: A group marked closed at the start

- **WHEN** the same stream has `closed_gop` set in its first group of pictures header, and B0
  has macroblocks that predict from the picture before the group, which the file does not hold
- **THEN** no frame is yielded, and the decoder ends with damage at the first frame, at the
  packet of B0, saying that a B picture at the start of the stream predicts from a picture before
  its group of pictures, which was not decoded, although the group is marked closed

#### Scenario: A closed group whose B pictures predict backward

- **WHEN** an MPEG-1 or an MPEG-2 elementary stream of 8 pictures starts with the pictures
  I6 B4 B5 in a group marked closed, and B4 and B5 predict from I6 only
- **THEN** all 8 frames of the stream are yielded, and no B picture is counted as left out
- **AND** with a macroblock of B4 that predicts from the picture before the group, the decoder
  ends with the same damage at the packet of B4
- **AND** with B4 predicting from I6 only and a macroblock of B5 that predicts from the picture
  before the group, B4 is yielded and the decoder ends with that damage at the packet of B5

#### Scenario: A closed group whose first B picture has no motion vectors

- **WHEN** a stream starts with a group marked closed, and the decoding library gives no motion
  vectors for its first B picture before the second I or P picture in decoding order, as it
  does for a picture of intra macroblocks only
- **THEN** no frame is yielded, and the decoder says at the first frame that it does not read
  the video, because nothing shows that the picture does not predict from a picture before its
  group

#### Scenario: An edit list that starts after the first picture

- **WHEN** an MP4 file without fragments stores the pictures I0 P3 B1 B2 and more, its edit list
  starts at B1 and holds 11 pictures, and B1 predicts from I0, which the decoding library decodes
  and the edit list leaves out
- **THEN** all 11 frames the edit list holds are yielded, and no B picture is counted as left
  out
- **AND** when another such file stores I6 B4 B5 and more in a group marked closed, its edit list
  starts at I6 and holds 6 pictures, I6 is the first picture the decoding library decodes, and B4
  and B5 predict from I6 only, all 6 frames are yielded
- **AND** when B4 predicts from the picture before the group instead, the decoder ends with
  damage at the packet of B4, although the edit list leaves B4 and B5 out

#### Scenario: B pictures later in the stream

- **WHEN** B pictures follow the second I or P picture of a stream
- **THEN** no B picture is counted as left out, and none is checked against the mark

### Requirement: An error about a stream that is never the video

The decoder SHALL NOT end with an error for a message the decoding library logs from one of its
own decoders for an audio, a subtitle or an attached stream, as no such stream is analysed. Every
other message SHALL end the decoding as damage, also one that names no stream. Why:
`docs/adr/0191-an-error-about-a-stream-seizurecheck-does-not-analyse-does-not-end-the-decoding.md`.

#### Scenario: Audio that starts inside a frame

- **WHEN** an MPEG transport stream or an MPEG program stream of 9 frames holds MPEG audio whose
  first packet starts inside an audio frame
- **THEN** the 9 frames are yielded and no error

#### Scenario: Damage to the audio and the video

- **WHEN** the same transport stream also has the data of a video packet overwritten
- **THEN** decoding ends with an error that quotes the video decoder

### Requirement: Only the video stream is read

The decoder SHALL let the decoding library look at every stream of a file while the file opens,
and SHALL then tell it to leave out the packets of every stream but the video it decodes, also of
a stream the container adds later. Why:
`docs/adr/0191-an-error-about-a-stream-seizurecheck-does-not-analyse-does-not-end-the-decoding.md`.

#### Scenario: Frames and times stay the same

- **WHEN** a file with audio is decoded
- **THEN** the stream picked, the frame rate, the frames and their times are the ones the
  library gives when it reads every stream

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
- **THEN** the error says the file is damaged and quotes FFmpeg's error, "Invalid data found when
  processing input"

### Requirement: Sequence parameter sets that describe the colours differently

The decoder SHALL end with an error that it does not read an H.264 or HEVC video when a sequence
parameter set cannot be read as far as the colours, or describes others than the first without both
stating every number that differs, in one range. The error SHALL name both. No difference SHALL be
allowed once an H.264 slice uses a set FFmpeg made up or one the stream replaced, or FFmpeg reads a
unit otherwise than the reader beside a made-up set. Why: ADRs 0192, 0340, 0614.

#### Scenario: Colours stated after a set that states none

- **WHEN** an H.264 or an HEVC stream of three frames whose sets describe no colours goes on with
  three frames whose sets describe BT.709, or the other way round
- **THEN** decoding ends with an error that it does not read the video, which names both
  descriptions

#### Scenario: A full range alone after a set that states no colours

- **WHEN** an H.264 stream whose sets describe no colours goes on with sets that state the full
  range and no colours
- **THEN** decoding ends with an error that it does not read the video

#### Scenario: Sets that describe the colours alike

- **WHEN** two H.264 or two HEVC streams whose sets describe BT.709 are joined
- **THEN** the six frames are yielded

#### Scenario: A made-up set that the stream replaces

- **WHEN** an H.264 stream in MXF that is 1920, 1440, 1280 or 960 pixels wide, progressive or
  interlaced, carries sets of its own that state the narrow range and BT.709
- **THEN** its three frames are yielded with the narrow range and BT.709

#### Scenario: AVC-Intra whose own sets describe no colours

- **WHEN** `avc-intra-100.mxf` or `avc-intra-50.mov` is decoded
- **THEN** its three frames are yielded, and the file is reported as one that states no colours

#### Scenario: A copy that holds the made-up set in its configuration record

- **WHEN** `h264-long-gop-copied-from-mxf.mp4`, which the ffmpeg program copied from an MXF file
  whose stream states the narrow range and BT.709, is decoded
- **THEN** its three frames are yielded with the narrow range and BT.709

#### Scenario: AVC-Intra without sets of its own

- **WHEN** `avc-intra-50-without-parameter-sets.mov` is decoded
- **THEN** its three frames are yielded, and the colours of the made-up set do not count for them

#### Scenario: The stream's own sets differ beside a made-up one

- **WHEN** `unproven-colour-description-after-none.mxf`, three frames whose sets describe no
  colours and three whose sets describe BT.709, is decoded
- **THEN** decoding ends after 3 frames with an error that it does not read the video, which
  names no description and the one of BT.709

#### Scenario: A made-up set that a slice used

- **WHEN** `unproven-avc-intra-50-parameter-sets-after-a-frame-without.mov`, whose first frame has
  no sets and whose second frame brings sets that describe no colours, is decoded
- **THEN** decoding ends before a frame is yielded, with an error that it does not read the
  video, which names the full range and BT.709 of the made-up set and no description

#### Scenario: A unit FFmpeg reads otherwise than the reader

- **WHEN** an H.264 stream whose first configuration holds a made-up set brings its own sequence
  parameter set, which states the narrow range and BT.709, and, before or after its own picture
  parameter set, a unit whose header byte has its top bit set, which FFmpeg skips, or a unit
  behind a length that holds the bytes 0, 0, 1, after which FFmpeg reads a unit of its own
- **THEN** decoding ends with an error that it does not read the video, which names the
  description of the stream's own set and the one of the made-up set

#### Scenario: A set of the configuration that FFmpeg did not make up

- **WHEN** an MP4 file whose configuration record holds the made-up set with another level, and
  whose frames bring sets that state the narrow range, is decoded
- **THEN** decoding ends before the first frame with an error that it does not read the video,
  which names both descriptions

#### Scenario: Sets that each state their colours

- **WHEN** an H.264 stream whose sets state BT.709 goes on with sets that state BT.601 in the same range
- **THEN** the frames of both are yielded, each with the colours of its own set

#### Scenario: A slice whose picture parameter set names a replaced set

- **WHEN** an H.264 stream brings a sequence parameter set of the same number with other stated colours, and
  a slice follows whose picture parameter set came before it
- **THEN** decoding ends with an error that it does not read the video, which names both descriptions

### Requirement: In HEVC the sets the base layer uses count

In an HEVC stream the decoder SHALL compare the sequence parameter sets that slices of the base
layer reach through their picture parameter sets, of whichever layer those sets are, as FFmpeg
keeps the sets of all layers in one list by their number.

#### Scenario: A set of another layer that replaces one the base layer uses

- **WHEN** a sequence parameter set of a higher layer that describes other colours takes the
  number of the set the base layer uses, and a slice of the base layer follows
- **THEN** decoding ends with an error that it does not read the video

#### Scenario: Sets a higher layer uses alone

- **WHEN** a higher layer, such as the alpha layer of an HEVC file with transparency, has sets
  of its own that describe other colours
- **THEN** the sets are passed over

### Requirement: Headers of other codecs that describe the colours differently

The decoder SHALL end with an error that it does not read an AV1, MPEG-4 Part 2, PNG or Motion
JPEG video when a header that states its colours (a sequence header, a visual object header, the
colour chunks of a picture, the comment `CS=ITU601`) differs from the first or cannot be read as
far as the colours, and the error SHALL name both. AV1 and MPEG-4 Part 2 headers of one range
that each state every number in which they differ SHALL be read where FFmpeg reads each. Why: ADRs
0196 and 0614.

#### Scenario: Colours stated after a header that states none

- **WHEN** an AV1 or an MPEG-4 Part 2 stream of three frames whose headers describe no colours
  goes on with three frames whose headers describe BT.709, or the other way round
- **THEN** decoding ends with an error that it does not read the video, which names both
  descriptions

#### Scenario: Colour chunks in some PNG pictures

- **WHEN** a stream of three PNG pictures without colour chunks goes on with three pictures with
  a `gAMA` and a `cICP` chunk, or the other way round
- **THEN** decoding ends with an error that it does not read the video, which names the chunks

#### Scenario: A colour chunk after the picture data of one PNG picture

- **WHEN** the last of six PNG pictures with a `cICP` and a `gAMA` chunk has its `gAMA` chunk
  after its `IDAT` chunk
- **THEN** decoding ends with an error that it does not read the video, which names the chunks
  of the first picture as "cICP and gAMA" and those of the last as "cICP and IDAT and gAMA"

#### Scenario: The range comment in some Motion JPEG pictures

- **WHEN** a Motion JPEG stream of three pictures with the comment `CS=ITU601` goes on with three
  full-range pictures without it, or the other way round
- **THEN** decoding ends with an error that it does not read the video

#### Scenario: Headers that describe the colours alike

- **WHEN** two AV1 streams, two MPEG-4 Part 2 streams, two PNG streams or two Motion JPEG
  streams whose headers describe the colours alike are joined
- **THEN** the six frames are yielded

#### Scenario: An MPEG-4 header after a picture of its packet

- **WHEN** a visual object header with other stated colours follows a picture in the same packet, where
  FFmpeg passes over it
- **THEN** decoding ends with an error that it does not read the video

#### Scenario: MPEG-4 frames before the first visual object header

- **WHEN** an MPEG-4 Part 2 stream has frames before its first visual object header, and that
  header states colours
- **THEN** decoding ends with an error that it does not read the video

### Requirement: Alternative transfer characteristics messages

The decoder SHALL read an H.264 or HEVC video with the transfer function of its alternative
transfer characteristics messages only where every coded video sequence comes after a message
that names the same transfer function, and SHALL end with an error that it does not read any
other video with such a message. Why, after ADR 0197:
`docs/adr/0201-every-coded-video-sequence-carries-the-alternative-transfer-message-and-an-unspecified-one-counts.md`.

#### Scenario: An HLG broadcast

- **WHEN** an HEVC stream whose sets state BT.2020 carries a message that names HLG before each
  key frame
- **THEN** every frame is read with the HLG transfer function

#### Scenario: A part without the message

- **WHEN** an HEVC stream with the message goes on with a coded video sequence without it, or
  the other way round
- **THEN** decoding ends with an error that it does not read the video

#### Scenario: Messages that name two transfer functions

- **WHEN** an HEVC stream whose messages name HLG goes on with messages that name PQ
- **THEN** decoding ends with an error that it does not read the video, which names both

#### Scenario: An H.264 stream with the message on key frames alone

- **WHEN** an H.264 stream from x264 carries the message before each IDR picture and not before
  the pictures between them, with one slice or two to a picture
- **THEN** every frame is read with the HLG transfer function

#### Scenario: An H.264 coded video sequence without the message

- **WHEN** an H.264 stream with the message goes on with a coded video sequence without it, or
  the other way round
- **THEN** decoding ends with an error that it does not read the video

#### Scenario: A message of an unspecified transfer function

- **WHEN** an H.264 or HEVC stream whose message names HLG goes on with a message whose transfer
  function is unspecified
- **THEN** decoding ends with an error that it does not read the video, which names both

#### Scenario: A message in a stream without parameter sets

- **WHEN** an AVC-Intra stream without parameter sets of its own carries a message that names HLG before
  each picture
- **THEN** decoding ends before the first frame with an error that it does not read the video

### Requirement: The same outcome in every run

The decoder SHALL decode on one thread by default, and MAY use opt-in frame threads for H.264,
HEVC, VP9, AV1 and ProRes when the caller falls back to one thread on any error. In either case it
SHALL give the same file the same frames, and a refused file the same error naming the same frame and
byte, in every run and on any number of processors. Why:
`docs/adr/0200-the-decoder-runs-on-one-thread.md`, narrowed by ADR 0395 and ADR 0603.

#### Scenario: Every fixture

- **WHEN** every decoder fixture is decoded five times
- **THEN** each gives the same frames and the same error, or none, every time

#### Scenario: Damage FFmpeg only logs

- **WHEN** the FFV1 fixture whose third frame has a wrong slice checksum is decoded twenty times
- **THEN** each decoding gives two frames and ends with an error at frame 3

#### Scenario: ProRes on several threads

- **WHEN** a ProRes file is checked with `--threads 1` and with `--threads 8`
- **THEN** both runs give the same report

#### Scenario: Damaged ProRes on several threads

- **WHEN** a ProRes file whose picture 200 is damaged is checked with `--threads 1` and with
  `--threads 8`
- **THEN** both runs refuse the file with the same message, which names frame 200

### Requirement: A Theora header among the packets

The decoder SHALL end with an error that it does not read the video when a Theora stream has a
header among the packets of its frames. Why: `docs/adr/0200-the-decoder-runs-on-one-thread.md`.

#### Scenario: Two chained Theora streams

- **WHEN** an Ogg file holds two Theora streams one after the other
- **THEN** decoding ends with an error that it does not read the video, at the first header of
  the second stream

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

### Requirement: An H.264 or HEVC recording that starts inside a stream

When the first picture of an H.264 or HEVC stream is not a random access picture whose parameter
sets the decoder holds, the decoder SHALL leave out and count every packet from that picture up to
the packet of the first random access picture, decode from that packet, and count the pictures
FFmpeg leaves out after it because they are shown before it. Why:
`docs/adr/0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md`.

#### Scenario: An H.264 stream with open groups cut inside a group

- **WHEN** an H.264 transport stream of 24 frames in groups of 12, whose picture at frame 12 is an
  I picture after a recovery point message, starts at its second picture
- **THEN** frames 12 to 23 of the whole stream are yielded, and the notes count 8 packets and 3
  leading pictures left out

#### Scenario: An HEVC stream with open groups cut inside a group

- **WHEN** the same frames coded as HEVC, with a clean random access picture at frame 12, start at
  their second picture
- **THEN** frames 12 to 23 are yielded, and the notes count 8 packets and 3 leading pictures left
  out

#### Scenario: Closed groups

- **WHEN** H.264 and HEVC streams with closed groups and an IDR picture at frame 12 start at their
  second picture
- **THEN** frames 12 to 23 are yielded, the notes count 11 packets left out and no leading picture

#### Scenario: A stream that starts at its random access picture

- **WHEN** the H.264 stream with open groups starts at the packet of frame 12
- **THEN** frames 12 to 23 are yielded, no packet is left out, and 3 leading pictures are

#### Scenario: A stream without a random access picture

- **WHEN** an H.264 stream that starts inside a longer stream holds no IDR picture and no picture
  of I slices alone after a recovery point message with a recovery frame count of 0 and the exact
  match flag
- **THEN** decoding ends with an error that says the stream holds no picture that decoding can
  start at, and the file is not read

#### Scenario: A frame missing after the start

- **WHEN** the H.264 stream with open groups that starts inside a group lacks the packet of the P
  picture at frame 16
- **THEN** decoding ends with an error that says at least one frame is missing

#### Scenario: A whole stream

- **WHEN** a stream starts with an IDR picture
- **THEN** every packet is decoded and the notes count nothing left out

#### Scenario: The count before the first frame is read

- **WHEN** the H.264 stream with open groups that starts inside a group is opened
- **THEN** the notes count the 8 packets left out before any frame is read

### Requirement: The length of the start that was left out

When the decoder left out the start of a video of any codec, the notes SHALL give the time from
the earliest picture time of the packets read up to the first frame, to that frame. They SHALL give
none when the packets state no earlier time or an edit list says where the video starts.

#### Scenario: A transport stream cut inside a group

- **WHEN** the H.264 stream with open groups starts at its second picture, frame 4, and the picture
  of frame 1 follows it
- **THEN** the length is that of 11 frames, from frame 1 to frame 12

#### Scenario: An edit list

- **WHEN** the H.264 stream with open groups that starts at the packet of frame 12 is in an MP4
  file whose edit list starts at the time of frame 12
- **THEN** the notes give no length

### Requirement: The parameter sets of an H.264 or HEVC recording that starts inside a stream

In a stream that starts inside a longer stream, a parameter set SHALL count as not held while only
a configuration with start codes carried it, a packet left out carried another form of it, or the
decoder took it with another form of the set it names. A picture after the start that names such a
set SHALL end decoding with an error that says so. Why:
`docs/adr/0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md`.

#### Scenario: A parameter set that a packet left out changed

- **WHEN** a stream that starts inside a longer stream has a packet left out that carries picture
  parameter set 1 in another form than the decoder holds, and a picture after the start names
  picture parameter set 1 before any packet sent carries it again
- **THEN** decoding ends at that picture with an error that says the decoder may hold another form
  of the set than the stream means at that picture

#### Scenario: A sequence parameter set that changed after its picture set

- **WHEN** an H.264 stream that starts inside a longer stream carries another form of sequence
  parameter set 0 without picture parameter set 0 after it, and the decoder took picture parameter
  set 0 with the first form
- **THEN** a picture that names picture parameter set 0 is no random access picture, and after the
  start it ends decoding with that error

#### Scenario: Sets that only a configuration with start codes carried

- **WHEN** a transport stream that starts inside a longer stream has a recovery point picture whose
  sets came only in the configuration FFmpeg made while it opened the file
- **THEN** that picture is no random access picture, and packets are left out up to one whose sets
  a packet carried

### Requirement: What FFmpeg logs before the first random access picture

When an H.264 or HEVC stream starts inside a longer one, the decoder SHALL NOT end the decoding
for the errors FFmpeg's own video decoders and its parser log, while they read ahead, that a
packet names a picture parameter set they do not hold by a number a stream may have, that it gave no
picture, or that an H.264 picture names a reference picture they do not hold. Every other error they
log while they read ahead SHALL end the decoding.

#### Scenario: Another error while the file opens

- **WHEN** the HEVC stream with open groups, as a bare stream that starts at its second picture,
  ends with an access unit delimiter and no picture, which FFmpeg's parser logs as an error while
  the file opens
- **THEN** decoding ends with that error as damage, and no frame is yielded

### Requirement: What FFmpeg logs about H.264 reference pictures from before the start

After an H.264 recovery point, on one thread, the decoder SHALL NOT end the decoding for FFmpeg's
messages that a reference picture from before the start is unused or discarded, or that a slice
lists a reference the decoder has no picture for. It SHALL forgive none once the encoder can hold no
picture from before the start or at a gap in the frame numbers.
Every other error SHALL end the decoding.

#### Scenario: A reference picture from before the start

- **WHEN** the H.264 stream with open groups starts at the I picture of frame 12, and the picture
  after it marks a picture from before frame 12 as unused, which FFmpeg logs as an error
- **THEN** frames 12 to 23 are yielded and no error

#### Scenario: A list of references longer than the pictures since the start

- **WHEN** an H.264 stream with open groups starts at the I picture of frame 36, whose frame number
  is so low that FFmpeg sees no gap before it, and a picture after it lists more references than
  were decoded since
- **THEN** the frames from frame 36 on are yielded and no error

#### Scenario: Field pictures from a recovery point on

- **WHEN** an H.264 stream of field pictures starts at a recovery point, and its first pictures list
  more references than were decoded since
- **THEN** every frame is yielded with the levels it was coded with, and the notes count no leading
  picture

#### Scenario: A field lost after the start

- **WHEN** the top or the bottom field of a later frame is missing from such a stream, and FFmpeg logs
  that a later reference list lacks a picture
- **THEN** decoding ends with an error that names the field left alone

### Requirement: The container of an H.264 or HEVC recording that starts inside a stream

When an H.264 or HEVC stream starts inside a longer one, the decoder SHALL check each packet it
leaves out against an AVI index as it checks a packet it decodes, SHALL end with an error that it
does not read the video when an MP4 edit list shows media from before the time of the first random
access picture, and SHALL NOT wait in the field model for a picture after that picture whose PES
time is earlier.

#### Scenario: AVI

- **WHEN** the H.264 stream with open groups that starts at its second picture is in an AVI file
  whose index lists every packet
- **THEN** frames 12 to 23 are yielded, and the notes count 8 packets left out

#### Scenario: An edit list from the first random access picture

- **WHEN** the H.264 stream with open groups that starts at the packet of frame 12 is in an MP4
  file whose edit list starts at the time of frame 12
- **THEN** frames 12 to 23 are yielded

#### Scenario: An edit list from before the first random access picture

- **WHEN** the H.264 stream with open groups that starts at its second picture is in an MP4 file
  whose edit list starts at the time of that picture
- **THEN** decoding ends with an error that the edit list shows the video track from before the
  first picture that decoding can start at, and the file is not read

#### Scenario: The fields of an interlaced recording

- **WHEN** the H.264 stream with open groups, coded as interlaced frames with the top field first
  in a transport stream, starts at its second picture, and the field model shows its fields
- **THEN** the 24 fields of frames 12 to 23 are shown, from the PES time of frame 12 on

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

### Requirement: The play count an animated image states

The decoder SHALL report how often a GIF, an APNG or an animated WebP states that it plays, as
browsers read it: for ever, or a number of plays with the first one counted. It SHALL report no
count for any other file, and the count SHALL NOT change which frames are yielded. Why:
`docs/adr/0205-the-play-count-an-animated-image-states-is-reported-and-the-analysis-still-loops.md`.

#### Scenario: Images that play for ever

- **WHEN** a GIF that stores a count of 0, an APNG with `num_plays` 0 and a WebP whose `ANIM`
  chunk stores 0 are opened
- **THEN** each reports that it plays for ever

#### Scenario: A GIF that stores a count of 2

- **WHEN** a GIF whose `NETSCAPE2.0` extension stores a count of 2 is read
- **THEN** it reports 3 plays

#### Scenario: A GIF with two extensions

- **WHEN** a GIF whose first `NETSCAPE2.0` extension stores 4 and whose last stores 0 is read
- **THEN** it reports that it plays for ever

#### Scenario: A GIF without the extension

- **WHEN** a GIF without a `NETSCAPE2.0` or `ANIMEXTS1.0` extension is read
- **THEN** it reports 1 play

#### Scenario: A video file

- **WHEN** an MP4 file is opened
- **THEN** no play count is reported

### Requirement: The crop a container states

The decoder SHALL report the crop a container states for the decoded stream, as the number of
rows off the top and the bottom and of columns off the left and the right that FFmpeg reads from
Matroska's `PixelCrop` elements or an MP4 clean aperture, and SHALL report none for a file without
one. It SHALL yield the stored frames, not cropped. Why:
`docs/adr/0204-a-file-whose-container-states-a-crop-gets-no-verdict.md`.

#### Scenario: A Matroska file with PixelCrop elements

- **WHEN** a Matroska file of 64 by 32 pixels whose `PixelCropLeft` and `PixelCropRight` are 16
  is opened
- **THEN** the crop is reported as 0 rows off the top and the bottom and 16 columns off the left
  and the right
- **AND** the frames are 64 by 32 pixels

#### Scenario: An MP4 file with a clean aperture

- **WHEN** that file copied to MP4 by the ffmpeg program, which writes the crop as a clean
  aperture box, is opened
- **THEN** the same crop is reported

#### Scenario: A file without a crop

- **WHEN** the same packets in a Matroska file without `PixelCrop` elements are opened
- **THEN** no crop is reported

### Requirement: The slots of the frame rate that hold no frame

When every frame time of a video file lies on the grid of the stream's frame rate, more than half
of the steps between frames are one frame duration, and some step spans more, the decoder SHALL
report how many slots of that grid hold no frame and where the first and the last start. Why:
`docs/adr/0206-frame-slots-that-hold-no-frame-are-named-in-the-report.md`.

#### Scenario: One frame missing from a constant rate

- **WHEN** the decoder reads a Matroska file of 25 frames per second without its frame at 200 ms
- **THEN** it reports one slot that holds no frame, at 200 ms

#### Scenario: Times rounded to a tick of the stream

- **WHEN** the decoder reads a stream of 30,000/1,001 frames per second whose times are stored in
  whole milliseconds, without one frame
- **THEN** it reports one slot that holds no frame

#### Scenario: Three single steps of five

- **WHEN** the decoder reads frames at 0, 40, 120, 160, 240 and 280 ms of a stream of 25 frames
  per second
- **THEN** it reports two slots that hold no frame, the first at 80 ms and the last at 200 ms

#### Scenario: Variable frame times

- **WHEN** the decoder reads frames at 0, 40, 120, 160 and 400 ms of a stream of 25 frames per
  second
- **THEN** it reports no slot

### Requirement: The frame rate of an elementary stream

An H.264, HEVC or AV1 elementary stream SHALL have the rate its timing information states, and an
MPEG-4 Part 2 one the fixed rate of its video object layer header or none. Why:
`docs/adr/0208-an-elementary-stream-has-the-frame-rate-its-headers-state.md` and
`docs/adr/0216-every-header-of-an-elementary-stream-states-its-frame-rate.md`.

#### Scenario: An H.264 stream of 30 frames per second

- **WHEN** an H.264 elementary stream whose timing information states 30 frames per second is
  opened
- **THEN** its frame rate is 30, and its frames are 1/30 s apart

#### Scenario: An AV1 stream of 30 frames per second

- **WHEN** an AV1 stream in the low overhead bitstream format whose sequence header states 30
  frames per second is opened
- **THEN** its frame rate is 30, and its frames are 1/30 s apart

#### Scenario: An MPEG-4 Part 2 stream with and without a fixed rate

- **WHEN** an MPEG-4 Part 2 elementary stream whose video object layer header states a time
  resolution of 30,000 and a fixed picture duration of 1001 ticks is opened, and one without a
  fixed duration
- **THEN** the first has the frame rate 30,000/1,001 and the second none

### Requirement: The frame rate of an MPEG elementary stream

The decoder SHALL report the frame rate of an MPEG-1 or MPEG-2 elementary stream as the
`frame_rate_code` of the first sequence header FFmpeg finds when it opens the stream states it,
in place of the 25 frames per second
FFmpeg states for every elementary stream: ISO/IEC 11172-2 clause 2.4.3.2, numbered as in its
Draft International Standard, and ISO/IEC 13818-2 table 6-4, numbered as decoders cite it, as no
edition of either text was at hand.

#### Scenario: An MPEG-1 elementary stream at 24,000/1,001 frames per second

- **WHEN** an MPEG-1 elementary stream whose sequence header states 24,000/1,001 frames per
  second is opened
- **THEN** the frame rate is reported as 24,000/1,001

#### Scenario: An MPEG-2 elementary stream at 24,000/1,001 frames per second

- **WHEN** an MPEG-2 elementary stream whose sequence header states 24,000/1,001 frames per
  second is opened
- **THEN** the frame rate is reported as 24,000/1,001

#### Scenario: A cut stream without a sequence header where FFmpeg looks

- **WHEN** an MPEG-1 elementary stream at 30 frames per second is opened whose first sequence
  header FFmpeg does not find when it opens the stream
- **THEN** the frame rate is reported as FFmpeg's 25

### Requirement: The frame times of an MPEG-1 elementary stream

The decoder SHALL give the frames of an MPEG-1 elementary stream no stored time: the first starts
at 0 and each next one a period of the rate of the first sequence header seizurecheck reads after the
one before, and every frame is counted as estimated. MPEG-2 elementary streams and MPEG-1 video in a container that
stores times SHALL keep FFmpeg's times. This is an interpretation, settled in
`docs/adr/0203-an-mpeg-1-elementary-stream-shows-each-frame-one-frame-period-after-the-one-before.md`.

#### Scenario: An MPEG-1 elementary stream with B pictures

- **WHEN** an MPEG-1 elementary stream of 9 frames at 25 frames per second with B pictures is
  decoded
- **THEN** the frames are 1/25 s apart, starting at 0, the last ends at 0.36 s, and 9 estimated
  timestamps are counted

#### Scenario: An MPEG-1 elementary stream that starts with an open group

- **WHEN** an MPEG-1 elementary stream at 25 frames per second whose first group is open is
  decoded
- **THEN** FFmpeg leaves out the B picture that predicts from before the stream, and the 5 frames
  left are 1/25 s apart, starting at 0

#### Scenario: An MPEG-1 elementary stream at 24,000/1,001 frames per second with B pictures

- **WHEN** an MPEG-1 elementary stream of 9 frames at 24,000/1,001 frames per second with B
  pictures is decoded
- **THEN** every frame is decoded, 1,001/24,000 s after the one before

#### Scenario: A cut MPEG-1 elementary stream without a sequence header where FFmpeg looks

- **WHEN** an MPEG-1 elementary stream at 30 frames per second is decoded whose first sequence
  header FFmpeg does not find when it opens the stream
- **THEN** the frames are 1/30 s apart, the rate of the sequence header seizurecheck reads first

#### Scenario: MPEG-1 video in a program stream

- **WHEN** a program stream with MPEG-1 video is decoded
- **THEN** the frames keep the times the program stream stores

### Requirement: The crop a stream states

The decoder SHALL yield the picture the crop a video stream states defines, at the exact column
and row on every edge. Why: `docs/adr/0212-the-crop-a-stream-states-is-applied-exactly.md`.

#### Scenario: A left crop of 2 columns

- **WHEN** an H.264 stream of 64 by 32 coded samples whose sequence parameter set crops 2 columns
  off the left, 2 rows off the top and 4 off the right and the bottom is decoded
- **THEN** each frame is 58 by 26 pixels, and its first column is column 2 of the coded picture

### Requirement: An elementary stream with a header that states no frame rate

The decoder SHALL refuse an H.264, HEVC or AV1 elementary stream once a header that FFmpeg's
parser takes frame times from states no frame rate, with a message that says how to put the
stream in a container at its rate. Why:
`docs/adr/0216-every-header-of-an-elementary-stream-states-its-frame-rate.md`.

#### Scenario: Streams without a rate

- **WHEN** an HEVC elementary stream without timing information or an AV1 stream whose sequence
  header has none is opened
- **THEN** the decoder refuses it and names a way to put it in a container at its rate

#### Scenario: A rate after none

- **WHEN** an HEVC elementary stream whose first parameter sets state no rate and whose later ones
  state 50 frames per second is decoded
- **THEN** the decoder refuses it and names a way to put it in a container at its rate

#### Scenario: No rate after one

- **WHEN** an HEVC elementary stream whose first parameter sets state 50 frames per second and
  whose later ones state no rate is decoded
- **THEN** the decoder hands out the frames it decoded before the later sets and then refuses the
  stream

### Requirement: The frame times of MPEG-1 video in an AVI file

The decoder SHALL give the frames of MPEG-1 video in an AVI file no stored time: the first starts
at 0 and each next one a period of the rate of the first sequence header seizurecheck reads after the
one before, and every frame is counted as estimated. A packet whose decoding time is missing or
not one period after the one before SHALL end the decoding unread. Settled in
`docs/adr/0213-mpeg-1-video-in-an-avi-file-shows-each-frame-one-frame-period-after-the-one-before.md`.

#### Scenario: MPEG-1 video in AVI with B pictures

- **WHEN** an AVI file of 9 frames of MPEG-1 video at 25 frames per second with B pictures and a
  time base of 1/25 s is decoded
- **THEN** the frames are one tick apart, starting at 0, the last ends at tick 9, and 9 estimated
  timestamps are counted

#### Scenario: MPEG-1 video in AVI without B pictures

- **WHEN** an AVI file of 9 frames of MPEG-1 video without B pictures at 25 frames per second is
  decoded
- **THEN** the frames are one tick apart, starting at 0

#### Scenario: MPEG-1 video in AVI that starts with an open group

- **WHEN** an AVI file of MPEG-1 video at 25 frames per second whose first group is open, with a
  time base of 1/600 s, is decoded
- **THEN** FFmpeg leaves out the B picture that predicts from before the stream, and the 5 frames
  left are 24 ticks apart, starting at 0

#### Scenario: MPEG-1 video copied into AVI from a program stream

- **WHEN** an AVI file of 9 frames at 25 frames per second that the ffmpeg program copied from a
  program stream, with a time base of 1/600 s, is decoded
- **THEN** the frames are 24 ticks apart, starting at 0

#### Scenario: MPEG-1 video in AVI whose decoding times step by another length

- **WHEN** an AVI file of MPEG-1 video is decoded whose seventh chunk is empty, or whose period
  of 1,001/24,000 s is no whole number of its ticks of 1/600 s, or which steps by 1/30 s while
  its sequence header states 25 frames per second
- **THEN** the decoding ends with an error that seizurecheck does not read the layout of the video,
  and there is no verdict

### Requirement: The index of the video of an AVI file

Where an AVI file has an index, a packet of the video that is not the next entry of the index as
FFmpeg read it before it read a packet, at the same decoding time and chunk, and an index with
entries left after the last packet, SHALL end the decoding unread, whatever the codec. Settled in
`docs/adr/0213-mpeg-1-video-in-an-avi-file-shows-each-frame-one-frame-period-after-the-one-before.md`
and `docs/adr/0221-an-avi-file-gets-a-verdict-only-where-its-indexes-agree-with-ffmpeg.md`.

#### Scenario: A file whose packets would leave its index

- **WHEN** an AVI file whose packets would leave its index is decoded
- **THEN** the order its chunks are stored in already refuses it when it opens, under "The two
  indexes of an AVI file", as in the scenarios below

#### Scenario: MPEG-1 video in AVI whose index leaves a chunk out

- **WHEN** an AVI file of MPEG-1 video is decoded whose index lists its fifth chunk as one of a
  stream the file does not have
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: Raw video in AVI whose index leaves a chunk out

- **WHEN** an AVI file of 9 frames of raw video is decoded whose only index, `idx1`, lists its
  fifth chunk as one of a stream the file does not have
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: MPEG-1 video in AVI whose index lists a chunk twice

- **WHEN** an AVI file of MPEG-1 video is decoded whose last index entry gives the seventh chunk,
  with the length of the last one
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: MPEG-1 video in AVI whose index lists a chunk it does not store

- **WHEN** an AVI file of MPEG-1 video is decoded whose last stored chunk is tagged as junk while
  its index lists it
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: MPEG-1 video in AVI without an index

- **WHEN** an AVI file of 9 frames of MPEG-1 video at 25 frames per second without an index is
  decoded
- **THEN** the frames are one tick apart, starting at 0

### Requirement: The two indexes of an AVI file

The decoder SHALL read both indexes of an AVI file's video as VLC does and SHALL refuse the file
before the first frame where VLC leaves out a stream before the video, the indexes list other
chunks in the first `RIFF` chunk, or the one VLC goes by gives a chunk another length, lists
other chunks than FFmpeg's index or than stored, in another order or none of the video, or ends
before a video chunk. Settled in
`docs/adr/0221-an-avi-file-gets-a-verdict-only-where-its-indexes-agree-with-ffmpeg.md`.

#### Scenario: Two indexes that list the same chunks

- **WHEN** an AVI file of 9 frames of raw video is decoded whose `idx1` and OpenDML index list
  the same chunks
- **THEN** the 9 frames are those of the source

#### Scenario: An idx1 that lists other chunks than the OpenDML index

- **WHEN** an AVI file of raw video is decoded whose OpenDML index lists every chunk and whose
  `idx1` gives its fifth entry the seventh chunk, or marks it as one of a stream the file does
  not have
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: An index that gives a chunk another length than it stores

- **WHEN** an AVI file of raw video is decoded whose `idx1` gives its fifth chunk the length of
  two chunks and a header
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: An index that lists a chunk twice in a row

- **WHEN** an AVI file of raw video is decoded whose `idx1` gives its fifth entry the start of
  the fourth chunk, which VLC then reads twice and FFmpeg once
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: A chunk stored after the last one the index lists

- **WHEN** an AVI file of raw video that sets `AVIF_MUSTUSEINDEX` is decoded whose `idx1` lists
  every chunk and which stores a copy of its first chunk after `idx1`, which FFmpeg does not read
  and VLC shows
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: Two chunks stored in another order than the index lists them

- **WHEN** an AVI file of raw video that FFmpeg reads by its index is decoded whose `idx1` lists
  the fifth chunk before the fourth
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: A stored chunk of a name no reader knows

- **WHEN** an AVI file of raw video is decoded whose last stored chunk has the name `ABCD`, or
  `99dc` in a file of one stream
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: A stream before the video that VLC leaves out

- **WHEN** an AVI file of raw video after PCM audio is decoded whose audio has a scale greater
  than its rate, so that VLC leaves the audio out and takes the video for its first stream
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: An index that lists the audio alone

- **WHEN** an AVI file of raw video after PCM audio is decoded whose `idx1` marks every chunk of
  the video as one of a stream the file does not have
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: Video after audio

- **WHEN** an AVI file of 9 frames of raw video after PCM audio is decoded
- **THEN** the 9 frames are those of the source

#### Scenario: Offsets of idx1 that FFmpeg counts from another start than VLC

- **WHEN** an AVI file of raw video that sets `AVIF_MUSTUSEINDEX` is decoded whose `idx1` lists
  the chunks from the second on, with offsets from the tag `movi`
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: Offsets of idx1 that FFmpeg and VLC count from the start of the file

- **WHEN** an AVI file of 9 frames of raw video is decoded whose `idx1` counts its offsets from
  the start of the file
- **THEN** the 9 frames are those of the source

#### Scenario: A file FFmpeg reads in the order of its index

- **WHEN** an AVI file of 9 frames of raw video that sets `AVIF_MUSTUSEINDEX` is decoded whose
  `idx1` lists every chunk
- **THEN** the 9 frames are those of the source

### Requirement: A file that falls short of the length its container states

The decoder SHALL end with a damage error where an AVI, IVF, FLV, ASF, Ogg or NUT file falls
short of what its container states about the whole file: its index, frame count, file size,
count of data packets or end-of-stream flag. Why:
`docs/adr/0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md`.

#### Scenario: A file cut before its last frame

- **WHEN** an AVI, IVF, FLV, ASF, Ogg or NUT file of 3 frames is cut at the packet boundary
  before its third frame
- **THEN** decoding ends with a damage error, whose message for an AVI, IVF, FLV, ASF or Ogg
  file names what the container states

#### Scenario: A complete file

- **WHEN** the complete files are decoded
- **THEN** every frame is yielded and no error

#### Scenario: A file written to a pipe

- **WHEN** an AVI, IVF, FLV or ASF file that FFmpeg wrote to a pipe is decoded
- **THEN** every frame is yielded, no error, and the decoder notes that the file states no length

### Requirement: A GIF or APNG file without the mark that ends it

Where decoding reaches the end of a file whose end seizurecheck read when it opened it, decoding
SHALL end with a damage error if the blocks of a GIF starting with its signature run to that
end without the trailer (GIF89a, section 27), or the chunks of an animated APNG do not end at a
complete `IEND` chunk (PNG Third Edition, 11.2.4): one that states no data and holds the CRC
`AE 42 60 82`. Bytes after the mark SHALL NOT count as a cut. ADR 0304 and ADR 0540 in
`docs/adr/` say why.

#### Scenario: A GIF without its trailer

- **WHEN** a GIF of 3 frames is cut before its trailer, or before the graphic control extension
  of its last image
- **THEN** decoding ends with a damage error that names the missing trailer, after the frames
  before the cut

#### Scenario: An APNG file without its IEND chunk

- **WHEN** `damaged-apng-without-its-end.apng`, `damaged-apng-cut-before-its-last-frame.apng` or
  `damaged-apng-cut-between-the-chunks-of-its-last-frame.apng` is decoded: an APNG file cut before
  its `IEND` chunk, before the `fcTL` chunk of its last frame, or between two data chunks of its
  last frame
- **THEN** decoding ends with a damage error that names the missing `IEND` chunk, after the frames
  FFmpeg reads

#### Scenario: An APNG file cut inside its IEND chunk

- **WHEN** `damaged-apng-cut-inside-its-iend-chunk.apng`, the APNG file of 3 frames
  `apng-frames-of-two-chunks.apng` cut 1 byte before its end, inside the CRC of its `IEND`
  chunk, is decoded
- **THEN** decoding ends with a damage error that names the missing `IEND` chunk, after the 3
  frames

#### Scenario: An APNG file with a data chunk named IEND

- **WHEN** `damaged-apng-with-a-data-chunk-named-iend.apng`, `apng-frames-of-two-chunks.apng` with
  the type of the second data chunk of its last frame changed to `IEND`, is decoded
- **THEN** decoding ends with a damage error that names the missing `IEND` chunk, after the 3
  frames FFmpeg reads

#### Scenario: An APNG file with an empty chunk named IEND before its last frame

- **WHEN** `damaged-apng-with-an-empty-chunk-named-iend-before-its-last-frame.apng`,
  `apng-frames-of-two-chunks.apng` with an empty chunk named `IEND`, whose CRC is four zero
  bytes, before the `fcTL` chunk of its last frame, is decoded
- **THEN** decoding ends with a damage error that names the missing `IEND` chunk, after the 2
  frames FFmpeg reads

#### Scenario: A complete GIF or APNG file

- **WHEN** a complete GIF file, or a complete APNG file that FFmpeg opens as an animation, is
  decoded
- **THEN** no damage error names a missing trailer or `IEND` chunk

#### Scenario: Bytes after the mark

- **WHEN** the blocks of a GIF reach its trailer, or the chunks of an APNG file reach its `IEND`
  chunk, and more bytes follow
- **THEN** the file counts as reaching its end, and the times of its frames follow the other
  requirements, such as the one for a GIF image without a graphic control extension

### Requirement: An ASF file whose data packets hold more frames than FFmpeg reads

The decoder SHALL refuse an ASF file when an independent count of complete selected-video
pictures exceeds the picture count in FFmpeg's packets. The count SHALL include supported H.264, HEVC,
MPEG-4 Part 2 and MPEG-2 picture layouts and exclude header-only objects. ADR 0243 defines
the bounded reading. Layouts without an independent count SHALL remain documented.

#### Scenario: A file of `asfmux` of which FFmpeg reads 2 of 3 frames

- **WHEN** a data packet holds 3 frames but its stated padding makes FFmpeg read 2
- **THEN** 2 frames are yielded and a not-read error names 3 held frames and 2 read frames

#### Scenario: Parsed codecs lose pictures after overstated padding

- **WHEN** an ASF file holds complete H.264, HEVC, MPEG-4 Part 2 or MPEG-2 pictures that
  FFmpeg silently skips after overstated padding
- **THEN** decoding ends with a not-read error naming both counts

#### Scenario: A complete file contains objects without pictures

- **WHEN** an otherwise readable ASF file holds codec headers or MPEG-2 zero stuffing in
  separate objects and FFmpeg reads every picture
- **THEN** those objects add no pictures and the completeness check does not refuse the file

#### Scenario: Objects span data packets

- **WHEN** a selected-video object spans consecutive payload fragments with matching offsets
- **THEN** its picture headers are counted after the complete object is assembled

#### Scenario: An ASF file FFmpeg reads whole

- **WHEN** an ASF file whose frames FFmpeg all reads is decoded, or one written to a pipe and cut
  at a packet boundary
- **THEN** every frame is yielded and no error

### Requirement: A complete file whose opening FFmpeg logs an error for

The decoder SHALL set aside FFmpeg's error "AMF_DATA_TYPE_STRING parsing failed" at the opening
of an FLV file only where it is the only message and the `onMetaData` tag reads whole, holds a
string value of 1,024 bytes or more and states the size the file has. Why:
`docs/adr/0234-a-complete-flv-file-whose-metadata-ffmpeg-cannot-read-gets-a-verdict.md`.

#### Scenario: A file of `flvmux` written to a file

- **WHEN** an FLV file whose metadata holds a string of 2,236 spaces and states the size of the
  file is decoded
- **THEN** every frame is yielded, no error, and no note on its length

#### Scenario: The same file cut short

- **WHEN** that file cut where the tag of the third frame starts is decoded
- **THEN** decoding ends with a damage error that names FFmpeg's message

#### Scenario: A NUT file written without an index

- **WHEN** a NUT file written with `-write_index 0` is decoded
- **THEN** decoding ends with a damage error that names FFmpeg's message

### Requirement: The size the RIFF header gives an AVI file

The decoder SHALL refuse an AVI file, with or without an index, before the first frame where a
chunk it stores from `movi` on is longer than the size its header `RIFF` gives plus 8 bytes, or
where FFmpeg would search byte by byte at a point after which such a chunk still fits, unless
that size is 0. Settled in
`docs/adr/0223-an-avi-file-gets-a-verdict-only-where-ffmpeg-reads-its-chunks-alike-from-a-pipe.md`.

#### Scenario: A chunk a byte longer than the size the RIFF header gives plus 8 bytes

- **WHEN** an AVI file of raw video without an index is decoded whose header `RIFF` gives the
  length of a chunk of the video less 9 bytes, so FFmpeg searches each chunk from a pipe
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: Chunks as long as the size the RIFF header gives plus 8 bytes

- **WHEN** an AVI file of 9 frames of raw video without an index is decoded whose header `RIFF`
  gives the length of a chunk of the video less 8 bytes
- **THEN** the 9 frames are those of the source

#### Scenario: A chunk that holds the next one

- **WHEN** an AVI file of raw video without an index whose header `RIFF` gives the length of a
  chunk less 8 bytes is decoded whose fifth chunk has the length of two chunks and a header, so
  FFmpeg finds the sixth inside it from a pipe
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: A RIFF size of 0

- **WHEN** an AVI file of 9 frames of raw video without an index is decoded whose header `RIFF`
  gives a size of 0
- **THEN** the 9 frames are those of the source

### Requirement: The length of a fragmented MP4

For fragmented MP4 decoded to its end, the decoder SHALL note unstated length unless it
verifies the selected video stream's total length or frame count against an independent
statement for that stream.

#### Scenario: A fragmented MP4 stops at a fragment boundary

- **WHEN** a fragmented MP4 without a stated total duration ends after its first or second
  complete fragment
- **THEN** the decoder yields the 3 or 6 frames present and notes unstated length with no
  missing frame count

#### Scenario: A fragmented MP4 has a random access index

- **WHEN** a fragmented MP4 of 9 frames has a random access index and no stated total duration
- **THEN** the decoder yields all 9 frames and notes unstated length with no missing frame count

#### Scenario: A box extends to EOF

- **WHEN** the last media data box of a fragmented MP4 of 9 frames has size zero
- **THEN** the decoder yields all 9 frames and notes unstated length

#### Scenario: A fragmented MP4 states a movie-wide total duration

- **WHEN** a fragmented MP4 with a 440 ms Movie Extends Header is decoded whole or cut after
  the second complete fragment without editing the header
- **THEN** the decoder yields the 9 or 6 frames present and notes unstated length with no
  missing frame count

### Requirement: Box sizes of a fragmented MP4

Decoding SHALL end with a damage error when a top-level box exceeds the file or the Movie
Extends Box exceeds its Movie Box. A top-level box whose size is zero extends to EOF.

#### Scenario: A cut inside a fragment's audio

- **WHEN** a cut after the fragment's last video sample leaves its media data box short
- **THEN** decoding ends with a damage error

#### Scenario: A broken media data size

- **WHEN** the size of a middle media data box is enlarged past EOF or shrunk to its header and leaves
  bytes that do not form valid boxes
- **THEN** decoding ends with a damage error

#### Scenario: A box size is invalid during movie discovery

- **WHEN** a fragmented MP4 has a Movie Box that extends past EOF or a Movie Extends Box
  that exceeds its parent
- **THEN** decoding ends with a damage error that names the box with the broken size

### Requirement: The footer stated by an MXF header

The decoder MUST refuse an MXF file as damaged when its header partition gives a nonzero
footer location and that location does not hold a complete footer partition pack inside the
file. Partition offsets MUST be relative to the first header partition, after any run-in.
When the header gives a zero footer location, the decoder MUST report unstated length.
Why: `docs/adr/0242-mxf-stated-footers-must-fit-the-file.md`.

#### Scenario: A cut in fill before the footer

- **WHEN** a complete MXF of 48 frames is cut in padding after its ninth essence item
- **THEN** decoding ends with a damage error instead of a verdict on the surviving prefix

#### Scenario: A complete file with a stated footer

- **WHEN** the complete MXF is decoded
- **THEN** all 48 frames are yielded without an unstated-length note

#### Scenario: A run-in before the header

- **WHEN** bytes precede the first header partition of a complete MXF
- **THEN** the decoder adds that run-in length to the footer offset

#### Scenario: No stated footer

- **WHEN** the header partition gives a zero footer location
- **THEN** the decoder reports unstated length instead of assuming a verified end

### Requirement: FLV tag bounds agree with the file

The decoder SHALL refuse an FLV file whose tag header, payload or following previous-tag
size exceeds the file, or whose previous-tag size disagrees with its tag length. The
initial previous-tag size SHALL be zero. A matching metadata file size SHALL NOT exempt
a file from these checks. Why: `docs/adr/0251-flv-tags-must-fit-and-agree-with-their-backward-sizes.md`.

#### Scenario: Same-length overwrite of the final GStreamer tag

- **WHEN** the final tag tail of the three-frame GStreamer fixture is replaced by the literal bytes of issue 250 without changing file length
- **THEN** the decoder yields two frames and ends with a damage error identifying the tag at byte 3225 as extending beyond the file
- **AND** the CLI exits 2 and creates no JSON report at a fresh output path

#### Scenario: Same-length overwrite of the final FFmpeg tag

- **WHEN** the final frame tag tail of the three-frame FFmpeg fixture is overwritten with the same literal bytes repeated to its length
- **THEN** the decoder yields two frames and ends with a damage error identifying the tag at byte 1341 as extending beyond the file
- **AND** the CLI exits 2 and creates no JSON report at a fresh output path

#### Scenario: Both intact writers

- **WHEN** the intact GStreamer and FFmpeg fixtures are decoded
- **THEN** each yields all three frames with no damage error and no unstated-length note

#### Scenario: The genuinely shortened GStreamer file

- **WHEN** the GStreamer fixture is cut before its third frame tag
- **THEN** it remains refused with the opening metadata error

#### Scenario: Coherent framing without a stated length

- **WHEN** an intact FLV written to a pipe has coherent tag framing but no stated total size
- **THEN** it decodes with the unstated-length note

### Requirement: H.264 counts follow active frame-number properties

Receiving an H.264 parameter set SHALL NOT clear the preceding reference-frame number.
A slice whose resolved frame-number width or gaps flag differs from that of the preceding
count SHALL start a new count. IDR pictures and unreadable slice descriptions SHALL retain their
handling. ADR 0265 records this reset policy.

#### Scenario: An unused PPS before a missing frame

- **WHEN** a valid unused PPS is inserted before the 3-to-5 gap of the generated H.264 fixture
- **THEN** decoding ends with damage identifying frame numbers 3 and 5
- **AND** no frames are returned after that error

#### Scenario: An unused PPS in a complete file

- **WHEN** the same unused PPS is inserted into the complete nine-frame control
- **THEN** every decoded frame and timestamp equals the original file's output

#### Scenario: Equivalent descriptions under different identifiers

- **WHEN** a PPS switches SPS identifiers without changing the active number width or gaps flag
- **THEN** a subsequent 2-to-4 gap is still detected

#### Scenario: A new width is selected by a slice

- **WHEN** a new eight-bit SPS/PPS arrives while slices still use four-bit numbers
- **THEN** the four-bit count continues
- **AND** selecting the eight-bit PPS starts a new count whose later gaps are still detected

#### Scenario: The active gaps flag changes

- **WHEN** a slice switches to or from a PPS that permits gaps
- **THEN** the count restarts at that slice
- **AND** subsequent gaps under a gaps-forbidden PPS are still detected

### Requirement: Picture facts precede presentation

The decoder SHALL retain each picture's actual field flags, repeat count, original timing
values and resolved-clock provenance before stream-level metadata flattens them. Raw frame
iteration SHALL retain its existing behavior. An independently stated source interval SHALL
be distinguished from a positive decoder duration. Unproved facts SHALL remain unknown.

#### Scenario: Field order changes between decoded pictures

- **GIVEN** three TFF pictures followed by three BFF pictures
- **WHEN** the caller reads per-picture metadata
- **THEN** the six orders retain the change
- **AND** the raw frame iterator retains its existing fixed format and note

#### Scenario: AVI declares a picture interval

- **GIVEN** a selected AVI stream with positive raw scale/rate and corroborated chunk timing
- **WHEN** the decoder exposes source intervals
- **THEN** it converts the declaration exactly into resolved timestamp ticks
- **AND** the last picture retains that independent duration
- **AND** missing declarations or a nonintegral conversion remain unknown

### Requirement: A typed unsupported decoding operation is not file damage

When FFmpeg returns `AVERROR_PATCHWELCOME` while decoding, seizurecheck SHALL return the existing
`NotRead` error with the decoding position. It SHALL retain the diagnostic logged for that
file, or the error-code text if there is no diagnostic. Classification SHALL use the typed
return value, not the diagnostic's wording. `AVERROR_INVALIDDATA` SHALL retain its damaged-file
classification. Why: `docs/adr/0255-typed-unsupported-decoding-is-not-damage.md`.

#### Scenario: Legal coefficients beyond the selected decoder's arithmetic

- **WHEN** FFmpeg returns `AVERROR_PATCHWELCOME` for legal MPEG coefficients requiring
  unsupported saturation or IDCT arithmetic
- **THEN** the decoder returns `NotRead`, not `Damaged`
- **AND** the command exits with code 2, gives no verdict and writes neither JSON nor HTML
- **AND** the diagnostic is preserved without describing the file as damaged

#### Scenario: A malformed coefficient escape

- **WHEN** an MPEG coefficient escape has the forbidden encoded level zero and decoding
  returns `AVERROR_INVALIDDATA`
- **THEN** the decoder returns `Damaged` and the command gives no verdict or report

#### Scenario: A supported boundary coefficient

- **WHEN** a legal MPEG-2 escape reconstructs to coefficient 2047 with supported IDCT arithmetic
- **THEN** decoding yields every frame and preserves the pinned decoded samples

### Requirement: Zero MPEG-2 macroblock quantiser updates are damage

The decoder SHALL end with a Damaged error when an MPEG-2 macroblock updates its
quantiser scale code to zero. This applies to intra macroblocks, P macroblocks
with implicit zero motion and P macroblocks with explicit motion. H.262, February
2000, sections 6.2.5, 6.3.16, 6.3.17 and 7.4.2.2, Table 7-6, define the update
and forbid zero. The command SHALL return exit 2 without a verdict or a fresh
JSON or HTML report.

#### Scenario: Each macroblock quantiser-update branch receives zero

- **WHEN** the first macroblock of a tiny MPEG-2 picture updates the code to zero
  in any of the three branches
- **THEN** the public decoder ends with Damaged
- **AND** the command gives no verdict or fresh report

#### Scenario: Nonzero controls remain readable

- **WHEN** the otherwise identical three-picture streams use quantiser code 2
- **THEN** all three frames decode with the pinned samples

### Requirement: Dolby Vision whose base layer is compatible with nothing

At open, the decoder SHALL refuse a Dolby Vision enhancement track FFmpeg pairs or a stream
whose configuration states no base layer, `dv_bl_signal_compatibility_id` 0 or profile 5.
For HEVC without a configuration it SHALL refuse a frame whose Dolby Vision metadata header
is unreadable or indicates profile 5. The error SHALL name Dolby Vision. For a configuration
or frame refusal it SHALL name the profile if known.
Other streams keep their colour description. See ADRs 0342, 0343 and 0423.

#### Scenario: Profile 5 in MP4

- **WHEN** `unproven-dolby-vision-profile-5.mp4`, whose `dvcC` box states profile 5 and the
  compatibility 0, is opened
- **THEN** opening ends with an error that it does not read the video, which names Dolby Vision
  profile 5, and no frame is yielded

#### Scenario: Profile 5 in Matroska

- **WHEN** `unproven-dolby-vision-profile-5.mkv`, whose block addition mapping states the same
  configuration, is opened
- **THEN** opening ends with the same error

#### Scenario: A base layer that is HDR10

- **WHEN** `dolby-vision-profile-8-hdr10.mp4` or `dolby-vision-profile-8-hdr10.mkv`, whose
  configuration states profile 8 and the compatibility 1, is decoded
- **THEN** its three frames are yielded with BT.2020, PQ and the narrow range, as the stream
  states them, and equal the source

#### Scenario: Another profile with the compatibility 0

- **WHEN** `unproven-dolby-vision-profile-8-compatible-with-nothing.mp4`, whose configuration
  states profile 8 and the compatibility 0, is opened
- **THEN** opening ends with the error for a base layer compatible with nothing, which names
  profile 8

#### Scenario: Profile 5 with another compatibility

- **WHEN** `unproven-dolby-vision-profile-5-with-hdr10.mp4`, whose configuration states profile 5
  and the compatibility 1, is opened, or a configuration states profile 5, a base layer in the
  stream and a compatibility from 2 to 15
- **THEN** opening ends with an error that the profile and the compatibility contradict each
  other

#### Scenario: A stream without a base layer

- **WHEN** `unproven-dolby-vision-without-a-base-layer.mp4`, whose configuration states profile
  8, the compatibility 1 and no base layer in the stream, is opened, or a configuration states no
  base layer in the stream with any profile and compatibility
- **THEN** opening ends with an error that the stream does not hold the pictures a player shows

#### Scenario: A base layer and an enhancement layer in one stream

- **WHEN** the configuration states profile 7, a base layer and an enhancement layer in the
  stream and the compatibility 6, and FFmpeg does not take the stream for the enhancement layer
  of two tracks
- **THEN** the video is read

#### Scenario: A configuration that ends before the compatibility

- **WHEN** the configuration FFmpeg hands on has seven bytes or fewer
- **THEN** opening ends with an error that seizurecheck cannot read the Dolby Vision
  configuration

#### Scenario: A configuration that ends with the compatibility

- **WHEN** the configuration FFmpeg hands on has eight bytes, the last of them the compatibility
  1, and states profile 8 and a base layer in the stream
- **THEN** the video is read

#### Scenario: An enhancement layer track that says it holds a base layer

- **WHEN** `unproven-dolby-vision-enhancement-layer-track-first.mkv` is opened, whose first
  video track states profile 7, an enhancement layer and a base layer in the stream, and whose
  second video track has no configuration
- **THEN** opening ends with an error that it does not read the video, which says that FFmpeg
  takes the stream for the enhancement layer of a Dolby Vision video in two tracks

#### Scenario: An enhancement layer track of a pair that states no base layer

- **WHEN** `unproven-dolby-vision-enhancement-layer-track-first-without-a-base-layer.mkv` is
  opened, whose first video track states profile 7, an enhancement layer and no base layer in
  the stream, and which FFmpeg pairs with the second
- **THEN** opening ends with the error for a stream without a base layer, which names profile 7

#### Scenario: The other track of the same pair

- **WHEN** `dolby-vision-profile-7-base-layer-track-first.mkv`, which holds the same tracks in
  the other order, is decoded
- **THEN** the three frames of its first track are yielded and equal the source

#### Scenario: A configuration that states both layers on the one track of a file

- **WHEN** `dolby-vision-profile-7-in-one-track.mkv` is decoded, whose one video track states
  profile 7, an enhancement layer, a base layer in the stream and the compatibility 6
- **THEN** FFmpeg pairs it with no track, and its three frames are yielded and equal the source

#### Scenario: HEVC with profile 5 metadata and no configuration

- **WHEN** the decoder reaches the third picture of `unproven-dolby-vision-profile-5.hevc`,
  whose first two pictures carry no Dolby Vision metadata
- **THEN** it returns an error naming Dolby Vision profile 5 and the reshaping it requires,
  after yielding two frames

#### Scenario: HEVC with profile 8 metadata and no configuration

- **WHEN** the decoder reads `dolby-vision-profile-8-hdr10.hevc`, whose third picture carries
  Dolby Vision profile 8 metadata
- **THEN** it yields all three pictures of the HDR10 base layer unchanged, in BT.2020 with
  PQ and the narrow range

#### Scenario: A decoded metadata header outside the frame side data

- **WHEN** an HEVC stream without a configuration has decoded Dolby Vision metadata whose
  header lies outside the data FFmpeg provides
- **THEN** the decoder refuses the picture and says the Dolby Vision header is unreadable

### Requirement: BT.2020 constant-luminance transfer selection

For H.273 V4 section 8.3 matrix code 10, the decoder MUST accept explicit transfer
codes 1, 6, 14 and 15 using their shared reconstruction curve. It MUST check the
exact tag before grouping it as SDR video. Other or absent transfer tags MUST
produce no verdict. Supported primaries, range, component depth and layout MUST
retain their independent meanings; decoded sample values MUST remain unchanged.

#### Scenario: Shared transfer curve aliases

- **WHEN** a supported planar file states matrix 10 and transfer 1, 6, 14 or 15
- **THEN** its colour description selects BT.2020 constant-luminance reconstruction
- **AND** its samples, stated primaries and range are retained

#### Scenario: A different SDR curve

- **WHEN** matrix 10 is paired with transfer 4, 5 or 7
- **THEN** decoding refuses the unsupported combination before analysis
- **AND** the transfer is not silently treated as the BT.709 reconstruction curve

#### Scenario: Missing reconstruction curve

- **WHEN** matrix 10 has no transfer tag
- **THEN** decoding refuses the missing reconstruction curve

#### Scenario: Missing primaries

- **WHEN** matrix 10 states a supported reconstruction curve but no primaries
- **THEN** the existing BT.2020 primary fallback applies and is marked as unstated

### Requirement: AVI chunks that contradict the file are damage

Where the list `movi` of an AVI file, read as FFmpeg reads stored chunks, holds a chunk named for
no stream, a `JUNK` chunk holding a whole chunk of a stream, or a chunk the file ends inside or
that reaches past the stated end of `movi`, or where `movi` states more bytes than the file has
beyond a missing pad byte, the decoder SHALL end with a damage error naming the chunk or list and
its byte. Why:
`docs/adr/0319-lengths-and-names-that-contradict-the-file-are-refused.md`.

#### Scenario: An AVI chunk named for no stream

- **WHEN** `damaged-chunk-named-for-no-stream.avi`, whose second chunk is named `0Xdc`, is
  decoded
- **THEN** decoding ends after 2 frames with a damage error that says the AVI chunk at byte 1576
  is named "0Xdc", which names no stream of the file

#### Scenario: A JUNK chunk that holds a picture

- **WHEN** `damaged-junk-chunk-holding-a-picture.avi` is decoded
- **THEN** decoding ends after 2 frames with a damage error that says the JUNK chunk at byte 1576
  holds a chunk of stream 0 at byte 1584

#### Scenario: A JUNK chunk that holds a change of palette

- **WHEN** `damaged-junk-chunk-holding-a-palette-change.avi` is decoded
- **THEN** decoding ends after 2 frames with a damage error that says the JUNK chunk at byte 1576
  holds a chunk of stream 0 at byte 1584

#### Scenario: An AVI file that ends inside a chunk

- **WHEN** `damaged-cut-inside-a-packet.avi`, `damaged-cut-inside-a-chunk-header.avi` or
  `damaged-junk-chunk-reaching-past-the-end.avi` is decoded
- **THEN** decoding ends with a damage error that says the file ends inside the chunk or its
  header at its byte

#### Scenario: A list movi that states more than the file or its chunks have

- **WHEN** `damaged-list-movi-reaching-past-the-end.avi` or
  `damaged-chunk-reaching-past-the-list-movi.avi` is decoded
- **THEN** decoding ends with a damage error that says the file ends inside the list movi at byte
  1236, or that the AVI chunk at byte 1880 reaches past the end of the list at byte 1236

#### Scenario: A corrupt packet of a chunk the file ends inside

- **WHEN** `damaged-chunk-named-for-no-stream-and-cut-inside-a-packet.avi` is decoded
- **THEN** decoding ends at the packet FFmpeg marks as corrupt with a damage error that says the
  file ends inside the AVI chunk at byte 1880

#### Scenario: Where the walk stops

- **WHEN** a list FFmpeg does not read into, a change of palette FFmpeg does not read whole, or a
  `RIFF` part `AVIX` comes before a contradiction, or a `JUNK` chunk longer than 99,999,992 bytes
  holds one
- **THEN** that contradiction gets no damage error from this check, and the walk goes on after
  the long `JUNK` chunk

#### Scenario: A JUNK chunk as long as VLC reads

- **WHEN** a `JUNK` chunk of 99,999,992 bytes holds a whole chunk of the video
- **THEN** decoding ends with a damage error that names the `JUNK` chunk and the chunk inside it

#### Scenario: An AVI file written to a pipe

- **WHEN** `unstated-length-written-to-a-pipe.avi` is decoded
- **THEN** it yields its 3 frames and no error

### Requirement: AVI lists inside movi that contradict the file are damage

Where a list or a part `AVIX` inside the list `movi` of an AVI file states fewer bytes than its
type, lies inside 16 other lists, or ends before a chunk inside it ends, the decoder SHALL end with
a damage error naming the list or the chunk and its byte. Why:
`docs/adr/0319-lengths-and-names-that-contradict-the-file-are-refused.md`.

#### Scenario: A list inside movi shorter than its type or than its chunks

- **WHEN** `damaged-list-shorter-than-its-type.avi`, with a list of 2 bytes,
  `damaged-avix-part-shorter-than-its-type.avi`, with a part `AVIX` of 3 bytes, or
  `damaged-chunk-reaching-past-its-list-rec.avi` is decoded, or a list inside `movi` states 3
  bytes
- **THEN** decoding ends with a damage error that names the list or the chunk and its byte

#### Scenario: An empty list inside movi

- **WHEN** a list inside `movi` states 4 bytes, only its type, and a chunk named for no stream
  follows it
- **THEN** the damage error names the chunk after the list, not the list

#### Scenario: Lists 16 deep

- **WHEN** a chunk of the video lies inside 16 lists `rec ` inside one another, and a chunk named
  for no stream follows them
- **THEN** the damage error names the chunk after the lists, not a list

#### Scenario: A list inside 16 others

- **WHEN** `damaged-list-inside-16-others.avi`, whose third chunk lies inside 17 lists `rec `, is
  decoded, or a list `INFO` lies inside 16 lists `rec `
- **THEN** decoding ends with a damage error that says the AVI list at its byte lies inside 16
  lists inside the list movi

### Requirement: MXF items that contradict the file are damage

The decoder SHALL end with a damage error that names the item and its byte where an MXF file,
read item by item from the furthest packet FFmpeg read, ends inside an item, its key or its
length, or where an item gives its length in more than 8 bytes or as the byte 0x80 alone. Why:
`docs/adr/0319-lengths-and-names-that-contradict-the-file-are-refused.md`.

#### Scenario: An MXF file cut inside an item or a fill item past the end

- **WHEN** `damaged-cut-inside-a-packet.mxf`, `damaged-cut-inside-a-key.mxf` or
  `damaged-fill-item-reaching-past-the-end.mxf` is decoded
- **THEN** decoding ends with a damage error that says the file ends inside the item or its
  header at its byte

#### Scenario: A length in 8 bytes, and bytes that start no key

- **WHEN** an item gives its length in 8 bytes, or the walk comes to bytes that start no key
- **THEN** the walk reads the length and goes on to the next item, or ends there without a
  finding, as FFmpeg looks for the next key

#### Scenario: A length FFmpeg does not read or reads as 0

- **WHEN** `damaged-fill-item-with-the-length-byte-89.mxf` or
  `damaged-fill-item-with-the-length-byte-80.mxf` is decoded
- **THEN** decoding ends with a damage error that says the MXF item at byte 8435 gives its length
  in 9 bytes, or gives no length, only the byte 0x80

#### Scenario: An MXF file written to a pipe

- **WHEN** `mpeg2-written-to-a-pipe.mxf` is decoded
- **THEN** it yields its 3 frames and no error

### Requirement: A feature the decoder does not implement is damage

Where a decoder for the video logs that it does not implement a feature, with the line of
`missing_feature_sample` in `libavutil/log.c`, the decoder SHALL end with a damage error that
names the decoder and the feature. Why:
`docs/adr/0319-lengths-and-names-that-contradict-the-file-are-refused.md`.

#### Scenario: H.264 data partitioning

- **WHEN** `damaged-missing-frame-after-a-data-partition.mp4` is decoded
- **THEN** decoding ends after 4 frames with the damage error
  `h264: data partitioning is not implemented`

### Requirement: A GIF that does not start with its signature is refused

Where the first `GIF87a` or `GIF89a` in a file FFmpeg reads as GIF does not start at byte 0, the
decoder SHALL end with a damage error that gives the byte where it starts and says that Chromium
does not show such a file. Why:
`docs/adr/0320-a-gif-that-does-not-start-with-its-signature-is-refused.md`.

#### Scenario: A GIF behind an ID3 tag

- **WHEN** `damaged-gif-behind-an-id3-tag.gif`, `gif-transparent.gif` behind an empty ID3v2.4
  tag of 10 bytes, is decoded
- **THEN** decoding ends after its 3 frames with a damage error that says the GIF signature is at
  byte 10, not at the start of the file

### Requirement: An animated PNG longer than FFmpeg's probe before its first frame

The decoder SHALL read a PNG file as an animation, with FFmpeg's APNG reader, where its chunks up
to the first `IDAT` chunk pass the test of FFmpeg's APNG probe read over the whole file, also
where they do not fit the bytes FFmpeg probes first. Why:
`docs/adr/0313-an-animated-png-longer-than-ffmpeg-s-probe-before-its-first-frame-is-read-as-an-animation.md`.

#### Scenario: A text chunk longer than FFmpeg's probe

- **WHEN** `apng-with-a-text-chunk-longer-than-ffmpeg-probes.apng`, `apng-rgba-8.apng` with a text
  chunk of 4,096 bytes after `IHDR`, is decoded
- **THEN** it is read with the `apng` reader, states that it plays for ever, and yields the 3
  frames of `apng-rgba-8.apng` at their times

#### Scenario: The same file written twice

- **WHEN** `apng-with-a-text-chunk-longer-than-ffmpeg-probes-written-twice.apng` is decoded
- **THEN** it yields the 3 frames of the first copy, as `apng-rgba-8.apng` gives them

### Requirement: Dual prime outside a P picture is damage

The decoder SHALL end with a Damaged error when a macroblock of an MPEG-2 picture that is not a
P picture has dual-prime prediction (ITU-T H.262, 02/2000, 7.6.1). The command SHALL return exit
2 without a verdict or a fresh JSON or HTML report. Why:
`docs/adr/0309-the-pinned-ffmpeg-build-refuses-forbidden-mpeg-macroblock-syntax.md`.

#### Scenario: Dual prime in a B picture

- **WHEN** one macroblock of the B picture of an interlaced MPEG-2 stream has dual-prime
  prediction, in both directions, forward or backward
- **THEN** the decoder ends with Damaged after the first frame
- **AND** the command gives no verdict or fresh report

#### Scenario: Dual prime in a P picture and frame prediction in a B picture

- **WHEN** the same macroblock has dual prime in a P picture, or frame prediction in the B
  picture
- **THEN** every frame decodes

### Requirement: Skipped macroblocks that leave their place are damage

The decoder SHALL end with a Damaged error when the last slice of an MPEG-1 or MPEG-2 picture ends
in skipped macroblocks, when a slice of an MPEG-2 picture skips or runs over the end of its row
(ITU-T H.262, 02/2000, 6.1.2; ISO/IEC 11172-2:1993, 2.4.1), and when a slice of a B picture skips
macroblocks after an intra one (H.262, 02/2000, 6.3.17). The command SHALL return exit 2 without a
verdict or a fresh report. ADR 0309 says why.

#### Scenario: A picture ends in skipped macroblocks

- **WHEN** the last slice of a P or B picture of an MPEG-1 or MPEG-2 stream ends in an address
  increment that reaches or passes the end of the picture, with no macroblock after it
- **THEN** the decoder ends with Damaged
- **AND** the command gives no verdict or fresh report

#### Scenario: A skip or a slice leaves its place

- **WHEN** a slice of an MPEG-2 P picture skips or runs over the end of its row, the last slice
  ends in an increment one macroblock short of the picture end, or a slice of a B picture skips
  macroblocks after an intra one
- **THEN** the decoder ends with Damaged

#### Scenario: Skipped macroblocks between coded ones

- **WHEN** a slice of a P or B picture skips two macroblocks between two coded ones, or one
  slice of an MPEG-1 picture skips over the end of a row
- **THEN** every frame decodes

### Requirement: Macroblock stuffing in MPEG-2 is damage

The decoder SHALL end with a Damaged error when the macroblock stuffing code, which MPEG-1 has
and MPEG-2 has not, stands before a later address increment of a slice of an MPEG-2 picture
(ITU-T H.262, 02/2000, 6.3.17 and D.9.2). The command SHALL return exit 2 without a verdict or a
fresh report. Before the first address increment of a slice, seizurecheck's own reading of the slice
start refuses the stream as one it does not read, as it did before. ADR 0309 says why.

#### Scenario: The stuffing code before a later address increment

- **WHEN** the stuffing code stands before the second address increment of a slice of an MPEG-2
  P or B picture
- **THEN** the decoder ends with Damaged
- **AND** the command gives no verdict or fresh report

#### Scenario: The same pictures without the code and in MPEG-1

- **WHEN** the MPEG-2 pictures lack the code, or an MPEG-1 stream holds it
- **THEN** every frame decodes

### Requirement: An intra DC below its range is damage

The decoder SHALL end with a Damaged error when an MPEG-2 intra DC coefficient is below zero (ITU-T
H.262, 02/2000, 7.2.1: 0 to 2^(8 + intra_dc_precision) - 1) and when an MPEG-1 DC differential has 9
bits or more (ISO/IEC 11172-2:1993, 2.4.2.8: the sizes 0 to 8). The command SHALL return exit 2
without a verdict or a fresh report. ADR 0309 says why.

#### Scenario: An intra DC of -1

- **WHEN** the first luma block of an MPEG-2 I picture has the DC value -1, at a DC precision
  of 8 or of 10 bits, or its second luma block goes from 255 to -1 through a differential of 9
  bits, in MPEG-2 or in MPEG-1
- **THEN** the decoder ends with Damaged before any frame
- **AND** the command gives no verdict or fresh report

#### Scenario: An intra DC at the edges of its range

- **WHEN** the luma blocks of an I picture have the DC values 0 and 255 at 8 bits, or 0 and 1023
  at 10 bits
- **THEN** every frame decodes

#### Scenario: An MPEG-1 differential of 8 bits

- **WHEN** the first luma block of an MPEG-1 I picture reaches the DC value -1 through a
  differential of 8 bits
- **THEN** every frame decodes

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

### Requirement: A frame that an MP4 edit list shows in part

The decoder SHALL time the frames of an MP4 or MOV video track by the track's edit list, which it
reads itself. A frame SHALL be yielded from the later of its own start and its edit's start, as
ISO/IEC 14496-12:2015, 8.6.6 notes for a sample an edit enters, and not past the edit's end. Why:
`docs/adr/0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md`.

#### Scenario: The first edit starts inside a frame

- **WHEN** a video of 18 frames at 25 frames per second has one edit that starts halfway through
  its first frame and lasts 690 ms
- **THEN** the first frame is yielded at 0 for 20 ms, the second at 20 ms, every later frame 40 ms
  after the one before, and the last frame ends at 690 ms

#### Scenario: Edits on frame boundaries

- **WHEN** every edit of a track starts on the composition time of a frame
- **THEN** the frames and their times are those FFmpeg gives when it applies the edit list

### Requirement: Empty edits and edits of no length

Empty edits before the first edit that shows media SHALL delay the frames, and a last edit of no
length SHALL run to the end of the media, also in a fragmented file. Why:
`docs/adr/0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md`.

#### Scenario: A fragmented file with an edit list

- **WHEN** the video of 18 frames is in fragments and its edit list holds one edit of no length
  from halfway through the first frame
- **THEN** the first frame is yielded at 0 for 20 ms, the second at 20 ms, every later frame 40 ms
  after the one before, and the last frame ends at 700 ms

### Requirement: A later edit that starts inside a frame

The decoder SHALL end with a not-read error where an edit after the first starts inside the time
a frame is shown for. Why:
`docs/adr/0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md`.

#### Scenario: A second edit that starts inside a frame

- **WHEN** a video's first edit shows its first two frames and its second edit starts halfway
  through its sixth frame
- **THEN** the two frames are yielded and decoding ends with a not-read error that names a later
  edit starting inside a frame

### Requirement: Edit lists that players read in different ways

The decoder SHALL end with a not-read error, naming the form, where an empty edit follows an edit
that shows media, an edit plays at another rate than 1, an edit's media starts before the end of
the edit before, an edit before the last has no length, or the list repeats outside an AVIF image
sequence. Why:
`docs/adr/0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md`.

#### Scenario: A dwell

- **WHEN** a video's only edit has the rate 0
- **THEN** opening ends with a not-read error that names the dwell, before any frame

### Requirement: Frame times the edit list cannot be laid over

The decoder SHALL end with a not-read error, naming the cause, where the fragments of a fragmented
file give a sample of the video track a negative composition offset, by which FFmpeg moves the
frame times, and where FFmpeg returns frames out of the order of their times at the border of an
edit. Why:
`docs/adr/0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md`.

#### Scenario: Fragments with negative composition offsets

- **WHEN** the video of 18 frames is in fragments with negative composition offsets and has an
  edit list
- **THEN** opening ends with a not-read error that names the negative composition offset, before
  any frame

### Requirement: DNxHD and DNxHR with whole chroma

Decoding SHALL end with an error that seizurecheck does not read the video, whose reason names the
4:4:4 chroma and what to do, at the first packet whose DNxHD or DNxHR frame header states 4:4:4
chroma. Why: `docs/adr/0485-dnxhd-and-dnxhr-with-whole-chroma-are-refused.md`.

#### Scenario: A DNxHR 444 file

- **WHEN** `dnxhr-444.mov` or `dnxhr-444.mxf` is opened
- **THEN** opening fails with an error that seizurecheck does not read the video, whose reason names
  the 4:4:4 chroma, before any frame

#### Scenario: A DNxHR 444 file with R'G'B'

- **WHEN** `dnxhr-444-rgb.mov` is checked, whatever `--threads` is
- **THEN** the error is the same, and does not call the file damaged

#### Scenario: DNxHD and DNxHR without whole chroma

- **WHEN** a DNxHD or DNxHR file of 4:2:2 chroma in MOV or MXF is decoded
- **THEN** its frames are handed out

### Requirement: Transparency stored as a second coded picture

Decoding SHALL end with an error that seizurecheck does not read the video, whose reason names
the transparency, at the first packet of a VP8 or VP9 stream that FFmpeg hands on with Matroska
block addition 1, which holds the opacity of the frame as a second coded picture. Neither a
track that says `AlphaMode` 1 nor a block addition with another number SHALL end the decoding
by itself. Why:
`docs/adr/0331-a-video-whose-transparency-is-a-second-coded-picture-is-not-read.md`.

#### Scenario: A VP9 or VP8 video with an alpha picture beside each frame

- **WHEN** `vp9-alpha.webm` or `vp8-alpha.webm` is opened: three frames coded by libvpx from a
  source with opacity, whose track says `AlphaMode` 1 and whose blocks each carry a block
  addition with the number 1
- **THEN** opening fails with an error that seizurecheck does not read the video, whose reason
  names the transparency, at the first packet and before any frame

#### Scenario: The block additions without the statement of the track

- **WHEN** `vp9-alpha-not-stated.webm`, the packets of `vp9-alpha.webm` under a track that does
  not say `AlphaMode`, is opened
- **THEN** opening fails with the same error

#### Scenario: The first alpha picture beside a later frame

- **WHEN** `vp9-alpha-after-opaque-frames.mkv` is decoded: three opaque frames and then the
  three frames of `vp9-alpha.webm`, joined in a Matroska file that is no WebM
- **THEN** the first three frames are yielded, and decoding ends with the same error at the
  packet of the fourth frame

#### Scenario: The statement of the track without a block addition

- **WHEN** `vp9-alpha-stated-without-alpha.webm`, opaque pictures under a track that says
  `AlphaMode` 1 with no block addition, is decoded
- **THEN** its three frames are yielded, and no frame counts as transparent

#### Scenario: A block addition with another number

- **WHEN** `vp9-block-addition-2.webm`, `vp9-alpha.webm` with the number 2 in each block
  addition, is decoded
- **THEN** its three frames are yielded, and no frame counts as transparent

#### Scenario: An opaque VP9 video

- **WHEN** `vp9-420-8.webm`, a VP9 video in WebM without block additions, is decoded
- **THEN** its three frames are yielded

### Requirement: The display matrix is read as the `ffmpeg` program reads it

The decoder SHALL read the display matrix as the `ffmpeg` program reads it: the angle
`av_display_rotation_get` gives, rounded to whole degrees, and the signs of entries 0, 3 and 4. It
SHALL report a rounded angle that is no multiple of 90 degrees as that angle, and a matrix whose
rounded angle is one but that does not move each pixel onto one other pixel as a distortion. The
frames of either SHALL stay as stored. This is an interpretation, recorded in ADR 0365.

#### Scenario: A turn by 45 degrees

- **WHEN** a file asks for a turn by 45 degrees
- **THEN** the display matrix is reported as an angle of 45 degrees
- **AND** the frames `PresentedVideo` yields are those stored

#### Scenario: A turn by 89.6 degrees

- **WHEN** a file asks for a turn by 89.6 degrees, which the `ffmpeg` program shows turned by 90
- **THEN** the display matrix is reported as a distortion
- **AND** the frames `PresentedVideo` yields are those stored

### Requirement: Every shown pixel keeps the samples of the stored pixel it shows

`PresentedVideo` SHALL repeat subsampled chroma to every pixel before it turns or mirrors a frame,
so that every pixel it yields has the samples the analysis reads for the stored pixel it shows. A
4:4:4 frame so equals the frame the `ffmpeg` program shows. That program turns each plane of
4:2:0 on its own, and where the direction it reverses has an odd number of pixels, its chroma
along that direction is one pixel off the luma.

#### Scenario: Each turn and mirror

- **WHEN** a file of 16 by 8 pixels in 4:4:4 asks for a turn by 90, 180 or 270 degrees, with or
  without a horizontal mirror, or for a horizontal mirror alone
- **THEN** each frame `PresentedVideo` yields has the format and the samples of the frame the
  `ffmpeg` program writes for it
- **AND** the frames `VideoFile` yields are those stored

### Requirement: MP4 and MOV sample tables that contradict themselves are damage

The decoder SHALL end with a damage error before the first frame where the time-to-sample box of
the video track it reads times another number of samples than its sample size box holds, or where
either box states another number of entries than it holds. The error SHALL say what contradicts
what and, for a box, give its byte. Why:
`docs/adr/0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md`.

#### Scenario: A table that times another number of pictures than it holds

- **WHEN** `damaged-sample-table-timing-24-of-25-pictures.mov`, the second video track of
  `damaged-sample-table-of-second-video-track-timing-9-of-10-pictures.mp4`, or
  `damaged-sample-table-before-fragments-timing-9-of-10-pictures.mp4`, whose table in the moov
  box times the pictures before the first fragment, is decoded
- **THEN** decoding ends before the first frame with a damage error that says the sample table of
  the video track times 24 pictures and holds 25, or times 9 and holds 10

#### Scenario: A sample size box that states more sizes than it holds

- **WHEN** `damaged-sample-table-sizes-26-stated-25-held.mp4` is decoded
- **THEN** decoding ends before the first frame with a damage error that says the MP4 `stsz` box
  at byte 6183 states 26 samples and holds 100 bytes of sizes, where they take 104

#### Scenario: Sample tables as tools write them

- **WHEN** a file with a timecode track and audio tracks beside the video, a variable frame rate
  and a turn, two video tracks, an empty table before DASH-style fragments, or a table of the
  first 10 pictures before the fragments is decoded, or the intact first track of
  `damaged-sample-table-of-second-video-track-timing-9-of-10-pictures.mp4`
- **THEN** it yields every picture and no error

### Requirement: A PNG file that holds a second PNG after the first

The decoder SHALL refuse a still PNG file read through FFmpeg's `png_pipe` reader when a second PNG starts after the first picture, naming the byte where it starts. This is an interpretation, settled in ADR 0412. Animated PNG files read through the `apng` reader SHALL NOT be refused for bytes after the first `IEND` chunk.

#### Scenario: A second PNG after the first

- **WHEN** `still-written-twice.png`, the still PNG fixture written twice into one file, is decoded
- **THEN** one frame is yielded and decoding ends with the reason "a second PNG starts at byte 134"

#### Scenario: A single PNG is unchanged

- **WHEN** `still.png`, a PNG file with one picture, is decoded
- **THEN** one frame is yielded and no error ends decoding

#### Scenario: An animated PNG is unchanged

- **WHEN** `apng-rgb-8.apng` is decoded once
- **THEN** every frame is yielded without an error refusing a second PNG

### Requirement: A refusal for ambiguous frame times points to the original file

When a frame time does not rise and the decoding time cannot place the frame, or frames come
out of time order at the start or end of an edit, the error SHALL name stream copy
(`ffmpeg -c copy`) as a common cause without assuming how the file was made. It SHALL
suggest checking a time range of the original file or cutting it again with re-encoding.

#### Scenario: Two frames with the same time and no decoding time to place the second

- **WHEN** a Matroska file at 30,000/1,001 frames per second stores times of 0, 33 and 33 ms
- **THEN** the command exits with 2, writes nothing to standard output and gives no verdict
- **AND** standard error names frame 3, gives both times in ticks and offers both remedies

#### Scenario: Frames out of order at an edit boundary

- **WHEN** an edit from 0 to 80 ms covers two frames at 0 ms and the next starts at 100 ms
- **THEN** decoding ends with a not-read error that explains why the edit is ambiguous
- **AND** the error gives the same stream copy advice

#### Scenario: The next frame repeats a time assigned by the decoder

- **WHEN** frame 9 was placed at 28,800 ticks and frame 10 has the same time with no way to place it
- **THEN** the command gives no verdict, names frame 10 and offers both remedies

### Requirement: One colour description applies to an animated PNG

The decoder SHALL use the colour tags of the first picture for every frame of an
animated PNG. Separate pictures in a stream of PNG files retain their own checks.

#### Scenario: A higher priority chunk beside gamma 2.2

- **WHEN** an animated PNG has a `gAMA` chunk of 45,455 and an `sRGB` chunk or a `cICP`
  chunk stating BT.709 primaries, the sRGB transfer function and full range
- **THEN** the command measures every frame with the sRGB curve and gives a verdict

#### Scenario: An embedded profile beside gamma 2.2

- **WHEN** the first picture of an animated PNG carries the Compact sRGB v4 profile and a
  `gAMA` chunk of 45,455
- **THEN** the command measures every frame with the sRGB curve and gives a verdict

### Requirement: A PNG with an embedded ICC profile

When an `iCCP` chunk supplies the colour description of a still or animated PNG, the
decoder SHALL recognise each profile that means sRGB or Display P3 (see "ICC profiles
that are recognised"). It SHALL use full-range RGB and the sRGB curve with BT.709 or
P3-D65 primaries respectively. For any other such profile it SHALL give no verdict and
name the profile. A usable `cICP` chunk takes precedence.
The report MUST NOT say the profile left the colours unstated.

#### Scenario: A Display P3 picture

- **WHEN** the embedded profile is Compact Display P3 v4
- **THEN** the report names `smpte432` primaries and `iec61966-2-1` transfer
- **AND** no rule set lists `colour-without-a-tag`

#### Scenario: A different profile with a familiar name

- **WHEN** the `iCCP` chunk named sRGB holds the linear Compact scRGB v2 profile
- **THEN** there is no verdict and the reason names the unsupported ICC profile

#### Scenario: A higher priority description

- **WHEN** the same picture has a `cICP` chunk stating BT.709 primaries, sRGB transfer and full range
- **THEN** the report gives the colours from `cICP`

### Requirement: A `cICP` chunk beside an embedded ICC profile

When a PNG has an `iCCP` chunk before the picture data, the decoder SHALL check
each `cICP` chunk there before using its tags. It SHALL refuse multiple `cICP`
chunks, a length other than four bytes, a matrix other than 0 or a range other
than 0 or 1. The reason SHALL identify the problem. ADR 0424 records this
interpretation.

#### Scenario: A stated narrow range

- **WHEN** the `cICP` bytes beside a profile are 1, 13, 0, 0
- **THEN** the report names the range `limited`

#### Scenario: A missing range or an extra byte

- **WHEN** a `cICP` chunk beside a profile has three or five bytes
- **THEN** there is no verdict and the reason gives the length

#### Scenario: A nonzero matrix or an invalid range

- **WHEN** the `cICP` bytes beside a profile are 1, 13, 1, 1 or 1, 13, 0, 2
- **THEN** there is no verdict and the reason names the matrix or range and its value

#### Scenario: More than one description beside a profile

- **WHEN** there is a `cICP` chunk on either side of the profile before the picture data
- **THEN** there is no verdict and the reason names the multiple `cICP` chunks

### Requirement: An ambiguous PNG colour description

The decoder SHALL refuse more than one `iCCP` chunk before the picture data. When
a `cICP` chunk leaves the primaries, transfer function or range unspecified and
FFmpeg omits the embedded profile, the decoder SHALL give no verdict and explain
why it cannot read the named profile. ADR 0424 records this interpretation.

#### Scenario: Two embedded profiles

- **WHEN** a PNG has a linear scRGB profile and then an sRGB profile before its picture data
- **THEN** there is no verdict and the reason names the multiple `iCCP` chunks

#### Scenario: An incomplete description beside an embedded profile

- **WHEN** a PNG has a `cICP` chunk with transfer code 2 and an embedded Compact sRGB v4 profile
- **THEN** there is no verdict and the reason explains that the incomplete `cICP` chunk keeps
  FFmpeg from supplying the profile

### Requirement: Check the colour description before measuring a PNG

The decoder SHALL check the length, matrix and range of a `cICP` chunk even
without an embedded profile. An `sRGB` chunk SHALL contain one rendering intent
byte from 0 to 3. The decoder SHALL refuse repeated chunks of either type and
identify the error before using the description.

#### Scenario: Different primaries in two chunks

- **WHEN** an animation states BT.709 then Display P3 in two `cICP` chunks and has no profile
- **THEN** the decoder refuses the repeated chunk

#### Scenario: A malformed rendering intent

- **WHEN** a PNG states a gamma and its `sRGB` chunk is empty or gives rendering intent 4
- **THEN** the decoder refuses the `sRGB` chunk and names the length or intent

### Requirement: Colour chunks after the default image

When an animated PNG has a separate default image, the decoder SHALL refuse
an `iCCP`, `cICP` or `sRGB` chunk between that image and the first animation
frame. The reason SHALL name the chunk and its location.

#### Scenario: A second profile after the default image

- **WHEN** the header states sRGB in an ICC profile and a Display P3 profile follows the default image
- **THEN** the decoder identifies the late `iCCP` chunk and gives no verdict

### Requirement: A refusal explains what the decoder cannot read

When a diagnostic from FFmpeg alone does not explain the problem, the error SHALL give a
plain reason before quoting the diagnostic. It SHALL keep the position when known. When a
colour tag is unsupported, the reason SHALL identify the property and tag and give guidance
on a supported alternative.

#### Scenario: No final index when opening a NUT file

- **WHEN** the NUT reader fails to find the final timestamp during opening
- **THEN** the error names the missing or unreadable final index and keeps
  `nut: read_timestamp failed.`
- **AND** the message does not assume a recording made without an index was cut

#### Scenario: A packet ends early

- **WHEN** the reader reports a truncated packet
- **THEN** the error explains that the file ends inside a packet and quotes the sizes

#### Scenario: The reader cannot decode a GIF picture

- **WHEN** the GIF decoder reports an LZW error
- **THEN** the error says which frame has unreadable picture data and quotes the decoder

#### Scenario: Unsupported transfer function

- **WHEN** a video states the linear transfer function
- **THEN** the error names the transfer function and explains how to supply a supported one

### Requirement: The frame rate of a raw DV file

The decoder SHALL report the frame rate of a raw DV file as FFmpeg's `r_frame_rate` for the
stream, in place of the average rate FFmpeg's raw DV reader states, which is one over the stream's
time base of 1/60,000 s. Why:
`docs/adr/0439-a-raw-dv-file-has-the-frame-rate-ffmpeg-finds-on-its-frames.md`.

#### Scenario: DV25 PAL in a raw DV file and in AVI

- **WHEN** a raw DV file and an AVI file that each hold DV25 PAL at 720 by 576 pixels are opened
- **THEN** each has the frame rate 25

#### Scenario: DV25 NTSC in a raw DV file

- **WHEN** a raw DV file that holds DV25 NTSC at 720 by 480 pixels in 4:1:1 is opened
- **THEN** its frame rate is 30,000/1,001

### Requirement: A container that states other colours than its stream

The decoder SHALL end before the first frame with the error that it does not read the video when
the container states a primaries, transfer function, matrix or range tag whose reading differs
from the one the frames are measured with, naming each such property both ways. It SHALL not
compare the matrix of an R'G'B' picture. Why:
`docs/adr/0440-a-container-and-a-stream-that-describe-the-colours-differently-get-no-verdict.md`.

#### Scenario: The stream states another transfer function than the MP4 or Matroska container

- **WHEN** an MP4 file and a Matroska file whose container states BT.709 and whose H.264 stream
  states the sRGB transfer function are decoded
- **THEN** each ends before its first frame with the error that the video is not read, naming
  the transfer function bt709 of the container and iec61966-2-1 of the stream

#### Scenario: The container states another transfer function than the stream

- **WHEN** an MP4 file whose `colr` box states the sRGB transfer function and whose stream states
  BT.709 is decoded
- **THEN** it ends before its first frame with the error that the video is not read

#### Scenario: The stream states another range than the container

- **WHEN** an MP4 file whose `colr` box states the narrow range and whose stream states the full
  range is decoded
- **THEN** it ends before its first frame with the error that the video is not read, naming the
  range narrow of the container and full of the stream

#### Scenario: A container tag without a reading

- **WHEN** the container states primaries by a number FFmpeg's reader keeps and seizurecheck has
  no reading for, such as 200, and the frames state BT.709
- **THEN** the decoder ends before the first frame with the error that the video is not read,
  naming the primaries number 200 of the container

### Requirement: Container colours that agree with other tags

A container tag SHALL agree with the frames where seizurecheck reads both alike, the BT.2020 curve
SHALL agree with HLG frames whose parameter sets state it under an alternative transfer message,
and in MXF gamma 2.2 and 2.8 SHALL agree. With the
constant-luminance matrix, a container curve the matrix cannot be undone with SHALL differ. Why:
`docs/adr/0440-a-container-and-a-stream-that-describe-the-colours-differently-get-no-verdict.md`.

#### Scenario: Two tags of one curve

- **WHEN** an MP4 file whose `colr` box states the BT.709 transfer function and whose stream
  states the one of SMPTE 170M is decoded
- **THEN** all its 9 frames are decoded

#### Scenario: The BT.2020 curve beside HLG

- **WHEN** an H.264 or HEVC file whose container and sequence parameter sets state the BT.2020
  transfer function and whose alternative transfer characteristics messages name HLG is decoded
- **THEN** its frames are decoded and measured as HLG

#### Scenario: HLG in the parameter sets under a BT.2020 container

- **WHEN** an HEVC file whose `colr` box states the BT.2020 transfer function and whose sequence
  parameter sets and alternative transfer characteristics messages both state HLG is decoded
- **THEN** the decoder ends before the first frame with the error that the video is not read,
  naming the transfer function bt2020-10 of the container and arib-std-b67 of the stream

#### Scenario: The one MXF label of both gammas

- **WHEN** an MXF file whose MPEG-2 stream states the transfer function of gamma 2.8, which
  FFmpeg reads from the MXF label as gamma 2.2, is decoded
- **THEN** all its 3 frames are decoded

#### Scenario: A curve the constant-luminance matrix cannot be undone with

- **WHEN** the frames state the constant-luminance matrix of BT.2020 and the BT.709 transfer
  function, and the container states the same matrix and the transfer function of SMPTE 240M
- **THEN** the decoder ends before the first frame with the error that the video is not read,
  naming the transfer function smpte240m of the container

### Requirement: The frames can be given another transfer function

The decoder SHALL give every frame the transfer function a caller names in its options in place
of the one the file states or the default, and SHALL keep the stated transfer function in what it
reports of the file. The command uses it to measure the same pictures on another display. This is
recorded in ADR 0433.

#### Scenario: A PNG that states a gamma of 2.2 read as SDR video

- **WHEN** an animated PNG with a `gAMA` chunk of 45,455 is opened with the transfer function of
  SDR video named in the options
- **THEN** every frame holds SDR video
- **AND** the stated transfer function is still the PNG gamma 0.45455, beside FFmpeg's tag for a
  display gamma of 2.2

### Requirement: A PNG that states a gamma carries it

The decoder SHALL give the frames of a PNG the transfer function of its gamma when a `gAMA` chunk
before the picture data has a value other than 0, no `iCCP` chunk stands there, and a frame
carries no transfer tag, or code 4 or 5 without a `cICP` chunk. It SHALL report the transfer
function FFmpeg's tag names beside it. ADR 0441 records this interpretation.

#### Scenario: A `gAMA` chunk of 1 / 1.8

- **WHEN** an animated PNG whose only colour chunk is `gAMA` with the value 55,556 is decoded
- **THEN** its frames carry the PNG gamma 0.55556, marked as stated
- **AND** the decoder reports no transfer function of FFmpeg's tag

#### Scenario: The chunk after the first `fcTL` chunk, or in a still picture

- **WHEN** an animated PNG has that chunk between its first `fcTL` chunk and its picture data, or
  a PNG file with one picture has it before its picture data
- **THEN** its frames carry the PNG gamma 0.55556

#### Scenario: The chunk after a `PLTE` chunk

- **WHEN** an animated PNG has that chunk after a `PLTE` chunk and before its picture data
- **THEN** the report names the transfer function `png-gamma-0.55556`

#### Scenario: A `gAMA` chunk of 1 / 2.2 alone

- **WHEN** an animated PNG whose only colour chunk is `gAMA` with the value 45,455 is analysed
- **THEN** the report names the transfer function `png-gamma-0.45455`
- **AND** the decoder reports a display gamma of 2.2 for FFmpeg's tag

#### Scenario: A `gAMA` chunk of 0

- **WHEN** an animated PNG whose only colour chunk is `gAMA` with the value 0 is opened
- **THEN** the colour description is sRGB primaries and transfer in full range, and the transfer
  function is not marked as stated

#### Scenario: An `sRGB` or `iCCP` chunk beside the `gAMA` chunk

- **WHEN** an animated PNG has an `sRGB` chunk, or the Compact sRGB v4 profile, and a `gAMA`
  chunk with the value 55,556
- **THEN** the report names the transfer function `iec61966-2-1`

#### Scenario: A `cICP` chunk that names no transfer function

- **WHEN** an animated PNG has a `cICP` chunk with transfer code 2, or with the code 200 that
  FFmpeg does not know, and a `gAMA` chunk with the value 55,556 or 45,455
- **THEN** the report names the transfer function `png-gamma-0.55556` or `png-gamma-0.45455`

#### Scenario: A `cICP` chunk that names a display gamma

- **WHEN** an animated PNG has a `cICP` chunk with transfer code 4 and a `gAMA` chunk with the
  value 55,556
- **THEN** the report names the transfer function `bt470m`

#### Scenario: A `gAMA` chunk after the picture data

- **WHEN** a PNG picture has its only `gAMA` chunk after its first `IDAT` chunk
- **THEN** the picture states no gamma

### Requirement: The transfer tag of a PNG frame decides which `gAMA` values are refused

For a PNG whose only colour chunk is `gAMA` before the picture data, the decoder SHALL use the
first frame's transfer tag without copying FFmpeg's ranges. FFmpeg 9.0.3 gives a tag for 45,356
to 45,554, 35,615 to 35,813, 38,363 to 38,561 and 99,901 to 100,099. The decoder SHALL refuse
the last two by transfer function name and give every other value other than 0 its gamma.

#### Scenario: The values inside and beside the ranges of codes 4 and 5

- **WHEN** the value is 45,355, 45,356, 45,554, 45,555, 35,614, 35,615, 35,813 or 35,814
- **THEN** the report names the transfer function `png-gamma-` and the gamma, such as
  `png-gamma-0.45356`

#### Scenario: The values beside the other two ranges

- **WHEN** the value is 38,362, 38,562, 99,900 or 100,100
- **THEN** the report names the transfer function `png-gamma-` and the gamma

#### Scenario: The ends of the other two ranges

- **WHEN** the value is 38,363 or 38,561
- **THEN** there is no verdict, and the reason includes "unsupported transfer function smpte428"
- **WHEN** the value is 99,901 or 100,099
- **THEN** there is no verdict, and the reason includes "unsupported transfer function linear"

### Requirement: A video whose pictures ask for two turns is not read

The decoder SHALL refuse a picture that asks for two turns, for another turn than the pictures
before it, or, as a key picture, for no turn after pictures that stated one. The error SHALL say
that the decoder does not read the layout of the video and SHALL name both turns in words. This
is an interpretation, recorded in ADR 0432.

#### Scenario: The container and the pictures disagree

- **WHEN** `unproven-display-orientation-against-the-container.mp4`, whose container asks for a
  turn by 90 degrees clockwise and whose stream asks for a turn by 90 degrees counter-clockwise,
  is decoded
- **THEN** decoding ends with an error before the first frame, which names both turns

#### Scenario: A later picture asks for another turn

- **WHEN** three pictures that ask for a turn by 90 degrees counter-clockwise are followed by three
  that ask for a turn by 90 degrees clockwise
- **THEN** three frames are yielded, and decoding ends with an error that names both turns

#### Scenario: A turn after pictures without one

- **WHEN** three pictures without a turn are followed by three that ask for a turn by 90 degrees
  counter-clockwise
- **THEN** three frames are yielded, and decoding ends with an error that names the turn and says
  the pictures before were shown as stored

#### Scenario: A key picture without a turn after pictures that stated one

- **WHEN** three pictures, the first of which asks for a turn by 90 degrees counter-clockwise, are
  followed by a key picture and two more pictures without a turn
- **THEN** three frames are yielded, and decoding ends with an error that names the turn and says
  that the ffmpeg program keeps it

#### Scenario: Pictures that state no turn after a key picture that states one

- **WHEN** a key picture asks for a turn by 90 degrees counter-clockwise and the pictures after
  it, up to the next key picture, state no turn
- **THEN** each of those frames is turned by 90 degrees counter-clockwise, as the `ffmpeg`
  program shows it

### Requirement: The rate the codec states where the Matroska reader approximates it

Where FFmpeg's Matroska reader states the fraction with no term above 30,000 that the nanosecond
duration of one frame at the codec's rate, cut off or rounded up, reduces to, the decoder SHALL
report the codec's rate as the frame rate. Why:
`docs/adr/0446-a-rate-ffmpeg-approximated-takes-the-rate-the-codec-states.md`.

#### Scenario: H.264 and HEVC at 120,000/1,001 in Matroska

- **WHEN** a Matroska file of H.264 or HEVC whose codec states 120,000/1,001 frames per second is
  opened, which FFmpeg's reader states as 29,011/242
- **THEN** its frame rate is 120,000/1,001, and frame n has the time n × 1,001/120,000 s

#### Scenario: 60,000/1,001 in Matroska

- **WHEN** the reader states 19,001/317 or 21,998/367 for a track whose codec states
  60,000/1,001
- **THEN** the frame rate is 60,000/1,001

#### Scenario: Rates the codec's rate does not explain

- **WHEN** the codec states 25 and the reader 50, or the codec 120,000/1,001 and the reader
  29,011/121
- **THEN** the frame rate is the one FFmpeg states

#### Scenario: A codec that states no rate

- **WHEN** the reader states 29,011/242 for a track whose codec states no rate, such as ProRes
- **THEN** the frame rate is 29,011/242

### Requirement: The edit rate the codec states in MXF

Where the codec of an MXF track states the track's edit rate and FFmpeg states another rate that
is not twice the edit rate, the decoder SHALL report the edit rate as the frame rate. Why:
`docs/adr/0446-a-rate-ffmpeg-approximated-takes-the-rate-the-codec-states.md`.

#### Scenario: H.264 at 120,000/1,001 in MXF

- **WHEN** an MXF file of H.264 with the edit rate 120,000/1,001 is opened, which FFmpeg states as
  120
- **THEN** its frame rate is 120,000/1,001

#### Scenario: A track of one field per edit unit

- **WHEN** an MXF track stores one field per edit unit and FFmpeg states twice its edit rate
- **THEN** the frame rate is the one FFmpeg states

### Requirement: Video above 60 frames per second

The decoder SHALL give each frame of H.264 and HEVC in MP4 and Matroska, of ProRes in MOV and of
H.264 in MXF at 100, 120,000/1,001 and 120 frames per second its exact time, frame n at n over
the frame rate, where the frames are evenly spaced and, in Matroska, the codec's headers state
the rate.

#### Scenario: The fixtures at 100, 120,000/1,001 and 120 frames per second

- **WHEN** each of the 16 fixtures at these rates is decoded
- **THEN** it states its rate, yields every frame, and frame n has the time n over that rate

#### Scenario: Seven changes within a second at 120 frames per second

- **WHEN** a clip at 120 frames per second holds seven full-frame changes, the first six 20 frames
  apart and the seventh 119 frames after the first
- **THEN** every rule set fails at the seventh change

### Requirement: The grid of the frame slots

The grid of the frame slots of a stream SHALL be the frame rate the decoder reports where an
elementary stream's headers state it or the decoder takes the codec's rate in place of FFmpeg's,
and FFmpeg's `r_frame_rate` for every other stream. Why:
`docs/adr/0208-an-elementary-stream-has-the-frame-rate-its-headers-state.md` and
`docs/adr/0446-a-rate-ffmpeg-approximated-takes-the-rate-the-codec-states.md`.

#### Scenario: A Matroska track whose codec states 120,000/1,001

- **WHEN** the decoder takes 120,000/1,001 from the codec of a Matroska track that FFmpeg states
  as 29,011/242
- **THEN** the grid of its frame slots is 120,000/1,001 frames per second

### Requirement: H.264 slices with conflicting visible rectangles get no verdict

When a slice selects a picture parameter set, the decoder SHALL compare the visible
rectangle bound to it with the current rectangle for the same sequence parameter set
number, where both are known. If any edge differs in luma samples, decoding SHALL stop
before that packet supplies a picture and the command SHALL give no verdict. This
comparison SHALL preserve the bound description for frame numbers.

#### Scenario: A replacement reveals an area hidden by the bound crop

- **WHEN** a slice selects the old picture set after its sequence set removes the right crop
- **THEN** decoding stops with a crop conflict and the command exits 2 without a verdict

#### Scenario: A crop moves without changing size

- **WHEN** the bound and current rectangles have equal dimensions but different origins
- **AND** a slice selects that picture set
- **THEN** the decoder refuses the packet

#### Scenario: No slice selects conflicting rectangles

- **WHEN** a repeated sequence set gives the same rectangle or a replacement is unused
- **THEN** the crop comparison does not refuse the stream

### Requirement: Pictures dropped where an HEVC sequence starts

The notes of an HEVC video SHALL give how many pictures that say they are shown FFmpeg returned no
frame for, after the first random access picture and its leading pictures, at how many starts of a
coded video sequence, and the times of the first frame after the first and after the last of these.
Pictures the edit list leaves out SHALL NOT count. The notes SHALL give none for other video, VVC aside.
Why:
`docs/adr/0484-pictures-ffmpeg-drops-where-an-hevc-sequence-starts-are-counted.md`.

#### Scenario: A broken link access picture

- **WHEN** an HEVC stream of 24 frames at 25 frames per second, bare or in a transport stream, has a
  broken link access picture at frame 12, and the three frames before it follow it in decoding order
- **THEN** 21 frames are yielded, and the notes give 3 pictures at 1 place, at the time of the frame of
  that picture

#### Scenario: A clean random access picture after the end of a sequence

- **WHEN** the same stream has a clean random access picture at frame 12 after a unit that ends a
  sequence, and frames 7 and 8 still wait to be shown when it comes
- **THEN** 19 frames are yielded, and the notes give 5 pictures at 1 place

#### Scenario: A whole stream

- **WHEN** an HEVC stream has a clean random access picture inside a sequence, or its sequences start
  with IDR pictures that let the pictures before them be shown
- **THEN** the notes give no dropped pictures

#### Scenario: An end of sequence that FFmpeg overlooks

- **WHEN** a unit that ends a sequence comes behind an access unit delimiter, in the packet of a clean
  random access picture, and pictures shown before that picture follow it
- **THEN** decoding ends with an error that says that FFmpeg returns the pictures in another order

#### Scenario: A skipped picture that is not shown

- **WHEN** the header of a leading picture that FFmpeg skips says that the picture is not output
- **THEN** it does not count

#### Scenario: A join outside the edit list

- **WHEN** the edit list of an MP4 file shows two of the three dropped pictures, or only the media from
  the join on
- **THEN** the notes give 2 pictures at the time of the last frame, or none

#### Scenario: An edit that starts inside the time of a dropped picture

- **WHEN** an edit starts after the time of a dropped picture and before the time of the next picture
- **THEN** the dropped picture counts, whatever duration its packet states

### Requirement: JPEG 2000 in MXF is read as the track describes it

The decoder SHALL take from the picture essence descriptors in a closed header of an MXF file, with
the matrix they state, whether JPEG 2000 pictures are Y'CbCr or R'G'B', and from the reference levels
of an RGBA descriptor the range of R'G'B'. It SHALL refuse a picture that FFmpeg decodes as R'G'B'
where they state no R'G'B' or name other components than R, G, B, and one with a fourth component. Why:
`docs/adr/0482-the-mxf-track-says-what-the-samples-of-its-jpeg-2000-pictures-are.md`.

#### Scenario: Y'CbCr 4:4:4

- **WHEN** an MXF file with a CDCI descriptor holds JPEG 2000 of 12 bits whose three components have
  one size, tagged BT.2020 and PQ, and its luma changes between the levels 1656 and 2008 in each frame
- **THEN** the frames are Y'CbCr with those levels of luma and the BT.2020 matrix, and every rule set
  fails the file

#### Scenario: The range of R'G'B'

- **WHEN** an MXF file with an RGBA descriptor of 12 bits has the reference levels 0 and 4095, and
  another the levels 256 and 3760
- **THEN** the frames of the first are R'G'B' in full range and those of the second in narrow range

#### Scenario: Filler, or no names

- **WHEN** the RGBA descriptor has filler after R, G and B, or names no component, and has the reference
  levels 256 and 3760
- **THEN** the frames are R'G'B' in narrow range

#### Scenario: Another kind of picture

- **WHEN** the RGBA descriptor names the components X', Y' and Z', or B, G and R, or a CDCI descriptor
  states no matrix, and FFmpeg decodes R'G'B'
- **THEN** decoding ends with an error that says seizurecheck cannot tell the colours, and no frame is
  yielded

#### Scenario: A component beside the colours

- **WHEN** JPEG 2000 in an MXF file has four components
- **THEN** decoding ends with an error that says seizurecheck does not read the video, and no frame is
  yielded

#### Scenario: R'G'B' under the descriptor of Y'CbCr

- **WHEN** a CDCI descriptor states the matrix of R'G'B', as FFmpeg's writer does
- **THEN** the frames are R'G'B' in the range the file states

#### Scenario: Another depth in the descriptor

- **WHEN** the CDCI descriptor states 16 bits for pictures of 12 bits
- **THEN** the frames have the samples of 12 bits

### Requirement: JPEG 2000 samples at the scale of their format

The decoder SHALL refuse JPEG 2000 video in any container where FFmpeg puts the samples into a format
of more bits without scaling them, and where FFmpeg decodes R'G'B' in a container other than MXF that
states a matrix of Y'CbCr. Why:
`docs/adr/0482-the-mxf-track-says-what-the-samples-of-its-jpeg-2000-pictures-are.md`.

#### Scenario: Samples of 11 bits

- **WHEN** a JPEG 2000 picture has 11 bits a sample, which FFmpeg puts into a format of 12 bits
- **THEN** decoding ends with an error that names the 11 bits, and no frame is yielded

#### Scenario: Y'CbCr 4:4:4 in MOV

- **WHEN** a MOV file with the BT.2020 matrix holds JPEG 2000 of three components of one size
- **THEN** decoding ends with an error that says seizurecheck cannot tell the colours

### Requirement: JPEG 2000 with a picture for each field

The decoder SHALL refuse JPEG 2000 video at the first packet that holds two code streams, of which
FFmpeg decodes only the first. It SHALL refuse an MXF file with JPEG 2000 video when a picture
descriptor in its header says that each item holds one field or that the fields are stored apart. Why:
`docs/adr/0483-jpeg-2000-with-a-picture-for-each-field-is-refused.md`.

#### Scenario: The two fields of a frame in one packet

- **WHEN** each packet of an MXF file holds a grey picture and after it a black or a white one
- **THEN** decoding ends with an error that names the two pictures in one packet, no frame is yielded,
  and the file is not called damaged

#### Scenario: One field in each packet

- **WHEN** the label of an MXF track says that each item holds one field of a frame
- **THEN** opening fails with an error that says each field is a picture of its own

### Requirement: A composition playlist is named

The decoder SHALL refuse the composition playlist of an IMF or a digital cinema package with an error
that names it and says what to check instead, and SHALL NOT open the files the playlist names. Why:
`docs/adr/0481-a-composition-playlist-is-refused-by-name.md`.

#### Scenario: An IMF package

- **WHEN** an XML file is opened whose first element is a composition playlist of SMPTE ST 2067-3
- **THEN** opening fails, and the error says to check an export of the whole composition or each MXF
  video track file

#### Scenario: A digital cinema package

- **WHEN** an XML file is opened whose first element is a composition playlist of SMPTE ST 429-7
- **THEN** opening fails, and the error says that the pictures of the package are in CIE XYZ and to
  export a video file

### Requirement: An animated WebP or AVIF with an ICC profile

When an animated WebP or the sample entry of an AVIF image sequence embeds a recognised profile, the
decoder SHALL use its primaries and transfer function. Matrix and range SHALL
stay those of the pictures. For any other profile it SHALL give no verdict and name the profile. It SHALL
give none where the file does not tell which colours all its pictures have. See ADR 0611.

#### Scenario: A Display P3 profile

- **WHEN** an animated WebP, or an AVIF with a `colr` box of type `prof` or `rICC`, embeds the Compact
  Display P3 v4 profile and its pictures state no primaries and no transfer function
- **THEN** the report names `smpte432` primaries and `iec61966-2-1` transfer
- **AND** no rule set says that the file does not state them

#### Scenario: An unsupported profile

- **WHEN** an animated WebP or an AVIF embeds the linear Compact scRGB v2 profile
- **THEN** there is no verdict and the reason names the profile

#### Scenario: Two profiles

- **WHEN** the sample entry of an AVIF embeds two profiles, or its sample entries do not all have the same one
- **THEN** there is no verdict and the reason says so

#### Scenario: A profile that not every viewer finds

- **WHEN** the header of a WebP does not announce the profile it holds, or the profile stands after the
  pictures
- **THEN** there is no verdict and the reason says so

#### Scenario: Other colours beside a profile

- **WHEN** the pictures or the `nclx` box of an AVIF state other primaries or another transfer function than
  its profile
- **THEN** there is no verdict, and the reason names the profile and the other colours

### Requirement: An MP4 or MOV video with an ICC profile

When the sample entry of an MP4 or MOV video, or one that is the header of a stream, embeds a recognised profile, the
decoder SHALL use its primaries and transfer function. Matrix and range SHALL stay those of the pictures. For any
other profile it SHALL give no verdict and name the profile. It SHALL give none where the file does not tell which
colours all its pictures have. See ADR 0617.

#### Scenario: A profile and no colour tags

- **WHEN** an MP4 or MOV video without colour tags has a `colr` box of type `prof` or `rICC` with the Compact
  Display P3 v4 profile
- **THEN** the report names `smpte432` primaries and `iec61966-2-1` transfer, and says that the file does not
  state the matrix

#### Scenario: An unsupported profile

- **WHEN** a video with or without colour tags embeds the linear Compact scRGB v2 profile
- **THEN** there is no verdict and the reason names the profile

#### Scenario: Other colours beside a profile

- **WHEN** a video that states BT.709 embeds a recognised profile
- **THEN** there is no verdict, and the reason names the profile and the other colours

#### Scenario: The gamma of PNG pictures beside a profile

- **WHEN** a MOV video of PNG pictures that state a gamma embeds a recognised profile
- **THEN** there is no verdict, and the reason names the profile and the gamma

#### Scenario: A copy in Matroska

- **WHEN** the header of a Matroska, MOV or MP4 stream is the whole sample entry of a MOV track without colour tags,
  which has a `colr` box with a profile
- **THEN** the profile counts as in a MOV file: the video is measured with its colours or gets no verdict

#### Scenario: Other colour tags in the header of a copy

- **WHEN** such an entry has a recognised profile and a `colr` box with the tags of BT.709
- **THEN** there is no verdict, and the reason names the profile and the other colours

#### Scenario: Two profiles

- **WHEN** the sample entry of a video embeds two profiles, or one and the entry in the header of its stream another
- **THEN** there is no verdict and the reason says so

#### Scenario: A damaged box with the colours

- **WHEN** a `colr` box in the sample entry of a video states a size that does not fit in the entry
- **THEN** there is no verdict, and the reason names the box and its size

### Requirement: A video whose pictures hold an ICC profile

The decoder SHALL measure a video whose pictures hold an ICC profile, or whose JPEG 2000 header beside the pictures
does, with the colours of that profile, by the rules for an MP4 or MOV video with one. It SHALL end the decoding, as
for a layout it does not read, at a picture that does not hold the profile of the first, and at one whose profile is
not whole. Why:
`docs/adr/0621-an-icc-profile-in-the-pictures-of-a-video-gives-its-colours.md`.

#### Scenario: A recognised profile

- **WHEN** a video without colour tags is Motion JPEG, TIFF, or JPEG 2000 with subsampled chroma, and a Display P3
  profile is in each picture or, for JPEG 2000, in the `jp2h` box of the track or a copy of it in the header of a MOV,
  Matroska, AVI or NUT stream
- **THEN** the video is measured with the primaries of Display P3 and the sRGB curve

#### Scenario: Another profile

- **WHEN** the pictures hold a profile that is not recognised, also in WebP files joined into one
- **THEN** there is no verdict and the reason names the unsupported ICC profile

#### Scenario: A profile that changes

- **WHEN** the third picture holds another profile than the first two, or the first picture alone holds one
- **THEN** decoding ends at the first picture that differs, with an error that says that the pictures do not all hold
  the same ICC profile

#### Scenario: A part of a profile

- **WHEN** the pictures of a Motion JPEG or JPEG-LS video hold the first of two parts of a profile and not the second,
  also where the track holds a whole one
- **THEN** there is no verdict and the reason says that the ICC profile is not whole

#### Scenario: A profile in one field

- **WHEN** each packet of a Motion JPEG video holds two fields and the profile stands in one of them
- **THEN** there is no verdict and the reason says that the pictures do not all hold the same ICC profile

#### Scenario: Two statements of the colours

- **WHEN** a JPEG 2000 picture holds a profile and another colour specification box, or the track and the pictures hold
  profiles with different colours
- **THEN** there is no verdict and the reason names the ICC profile

### Requirement: ICC profiles that are recognised

The decoder SHALL recognise an ICC profile as sRGB or Display P3 when its nine numbers for red, green and blue are
each within 32 / 65,536 of that colour space, and each of its three curves is the sRGB curve to within half of a
step between two values of 8 bits. It SHALL NOT recognise a profile with a tag that a viewer can follow in place of
those, unless it is a `cicp` tag with the same colours, or one that does not lead from RGB to XYZ. See ADR 0618.

#### Scenario: The same colours in other bytes

- **WHEN** a file embeds the Compact sRGB v2 "magic" profile, which holds the sRGB curve in a table of 182 values
- **THEN** the report names `bt709` primaries and `iec61966-2-1` transfer, as for the Compact sRGB v4 profile

#### Scenario: Primaries at the edge

- **WHEN** one number of an sRGB profile is off by 32 / 65,536, and in another file by 33 / 65,536
- **THEN** the first profile is recognised and the second is not

#### Scenario: A curve at the edge

- **WHEN** a table of 1,024 values holds 14,176 at the value 512, where the sRGB curve has 14,056.9 and half of a step
  is 119.7, and in another file 14,177
- **THEN** the first profile is recognised and the second is not

#### Scenario: One other curve

- **WHEN** the curve of one channel alone is a power of 2.2
- **THEN** the profile is not recognised

#### Scenario: Tables of colours

- **WHEN** an sRGB profile also holds the tag `A2B0`
- **THEN** the profile is not recognised

#### Scenario: A code of the colours

- **WHEN** an sRGB profile also holds a `cicp` tag with the codes 1, 13, 0 and 1, and in another file 1, 16, 0 and 1
- **THEN** the first profile is recognised and the second is not

#### Scenario: A tag twice

- **WHEN** the table of an sRGB profile names the curve of red twice
- **THEN** the profile is not recognised

### Requirement: An animated WebP of another length than its header states

The decoder SHALL end with a damage error where an animated WebP is shorter than its RIFF header states, or where
a frame of it ends after the stated end. Other data after that end SHALL NOT count as damage where FFmpeg passes
over it. Where the header states a length of 0, the decoder SHALL note that the file states no length. The record
is ADR 0615.

#### Scenario: A file cut between two frames

- **WHEN** an animated WebP of 20 frames and 1,124 bytes is cut after its second frame, at byte 152
- **THEN** 2 frames are yielded, and then a damage error that names both lengths

#### Scenario: Frames after the stated end

- **WHEN** the header of the whole file states 152 bytes
- **THEN** decoding ends with a damage error that names the stated length and the byte where a later frame ends

#### Scenario: Text after the stated end

- **WHEN** a line of text follows the whole file
- **THEN** 20 frames are yielded and no error

#### Scenario: Bytes after the stated end that FFmpeg refuses

- **WHEN** 16 bytes of the value 255 follow the whole file
- **THEN** 20 frames are yielded, and then a damage error

#### Scenario: A file without a stated length

- **WHEN** an animated WebP that the encoder `libwebp` of FFmpeg wrote to a pipe is decoded
- **THEN** every frame is yielded, no error, and the decoder notes that the file states no length

### Requirement: An H.264 field picture without the other field of its frame

The decoder SHALL end the decoding with a damage error at an H.264 field picture that is followed by
the end of the stream or by a picture that is not the other field of its frame. The error SHALL name the
parity and the frame number of the field and SHALL say that at least one field is missing, there or
before it. Why: `docs/adr/0560-an-h264-field-picture-without-the-other-field-of-its-frame-is-refused.md`.

#### Scenario: Whole streams

- **WHEN** an H.264 stream codes some frames as two field pictures and others as one picture, bare, in a
  transport stream or in MP4
- **THEN** every frame is yielded with the levels it was coded with

#### Scenario: A second field that is missing

- **WHEN** the bottom field of a frame is missing from such a stream, whether or not other frames depend
  on that frame
- **THEN** decoding ends with an error that names the top field left alone

#### Scenario: A first field that is missing

- **WHEN** the top field of a frame is missing from such a stream, whether or not other frames depend on
  that frame
- **THEN** decoding ends with an error that names a bottom field left alone

#### Scenario: The last field of the stream is missing

- **WHEN** the stream ends after the first field of a frame
- **THEN** decoding ends with an error that names that field

#### Scenario: A first field that starts the order count again

- **WHEN** the first field of a frame marks every earlier picture as unused for reference, and the second field has
  the frame number 0
- **THEN** every frame is yielded with the levels it was coded with

#### Scenario: A second field that keeps its number

- **WHEN** the first field of the frame with the number 2 marks every earlier picture as unused for reference, and
  the second field has the number 2 and not 0
- **THEN** decoding ends with an error that names the top field with the frame number 2

#### Scenario: Two lost fields around the number 0

- **WHEN** a stream lost the bottom field of the frame with the number 15 and the top field of the frame after
  it, which has the number 0
- **THEN** decoding ends with an error that names the top field with the frame number 15

### Requirement: Every picture of an H.264 stream in the order it is shown in

The decoder SHALL hold back as many pictures of an H.264 stream as its level allows, up to 15, where the
stream does not state how many are out of order. It SHALL end the decoding, as for a layout it does not read,
when FFmpeg drops a picture that comes after one shown later, or returns it after 16 such pictures. Why:
`docs/adr/0610-an-h264-stream-of-which-ffmpeg-drops-a-picture-gets-no-verdict.md`.

#### Scenario: A stream that states no number

- **WHEN** an H.264 stream of 13 pictures needs one picture held back at first and two later on, and does not
  state how many are out of order
- **THEN** all 13 frames are yielded in the order they are shown in

#### Scenario: A stream that states the right number

- **WHEN** the same stream states that at most two pictures are out of order
- **THEN** all 13 frames are yielded in the order they are shown in

#### Scenario: A stream that states too small a number

- **WHEN** the same stream states that at most one picture is out of order
- **THEN** decoding ends with an error that says that FFmpeg drops a picture or shows it later

#### Scenario: A picture that comes far too late

- **WHEN** a picture of a stream that does not state how many are out of order comes after 15 pictures that
  are shown later, and in another stream after 16
- **THEN** all frames of the first stream are yielded in the order they are shown in, and decoding of the
  second ends with the same error

#### Scenario: A stream that needs pictures held back after one that needs none

- **WHEN** a stream that states that no picture is out of order goes on with the stream of 13 pictures, which
  states two or no number
- **THEN** decoding ends with the same error

### Requirement: H.264 frame numbers that skip the number they start again from

In an H.264 stream whose order counts have type 1 or 2, unless its frame numbers already show a missing frame,
the decoder SHALL end the decoding, as for a layout it does not read, at a picture that has a lower frame number
than the picture before it, is no IDR picture and does not have the number 0. Why:
`docs/adr/0610-an-h264-stream-of-which-ffmpeg-drops-a-picture-gets-no-verdict.md`.

#### Scenario: Skipped numbers that pass 0

- **WHEN** the frame numbers of a stream with order counts of type 2 are 0, 2, 4 and so on up to 14, and then 0
  and 2
- **THEN** every frame is yielded in the order it is shown in

#### Scenario: Skipped numbers that leave 0 out

- **WHEN** the frame numbers of such a stream are 0, 3, 6 and so on up to 15, and then 2 and 5
- **THEN** decoding ends with an error that says that the stream skips the frame number 0

### Requirement: An H.264 order count that starts again without an IDR picture

The decoder SHALL end the decoding, as for a layout it does not read, where a picture that is no IDR picture
starts the H.264 order count again and states a lower count than a picture before it, is the second field of a
frame with a count of type 0 or has one of type 1, or where FFmpeg counts the pictures after it by different
turns. It SHALL do so at a slice header it cannot read far enough. Why:
`docs/adr/0610-an-h264-stream-of-which-ffmpeg-drops-a-picture-gets-no-verdict.md`.

#### Scenario: A higher count

- **WHEN** the first or the second picture of an H.264 stream marks every earlier picture as unused for
  reference and states the highest order count so far
- **THEN** every frame is yielded in the order it is shown in

#### Scenario: A lower count

- **WHEN** the third picture of a stream marks every earlier picture as unused for reference and states a
  lower order count than the second
- **THEN** decoding ends with an error that says that the order of the pictures starts again

#### Scenario: Two restarts

- **WHEN** two reference pictures mark every earlier picture as unused for reference, with a picture that is no
  reference picture after each, and each states the highest order count so far
- **THEN** every frame is yielded in the order it is shown in

#### Scenario: Order counts of type 1

- **WHEN** a picture of a stream whose order counts have type 1 marks every earlier picture as unused for
  reference
- **THEN** decoding ends with the same error

#### Scenario: A second field

- **WHEN** the third frame of a stream is two field pictures, of which the second marks every earlier picture as
  unused for reference
- **THEN** decoding ends with the same error

#### Scenario: A slice header that cannot be read

- **WHEN** the memory management operations of a reference picture hold one that does not exist
- **THEN** decoding ends with an error that says that a slice header cannot be read

#### Scenario: Pictures half a turn away

- **WHEN** the fourth picture of a stream does so with the order count 130 of 256, and the next two
  pictures, of which the first is no reference picture, have the counts 2 and 4
- **THEN** decoding ends with the same error

### Requirement: The pictures of an HEVC stream in the order they are shown in

The decoder SHALL end the decoding, as for a layout it does not read, at a frame of an HEVC stream that FFmpeg
returns after one that is shown later or has the same picture order count, or whose own count is not known.
Why:
`docs/adr/0616-an-hevc-stream-whose-pictures-ffmpeg-returns-out-of-order-gets-no-verdict.md`.

#### Scenario: Too few pictures stated out of order

- **WHEN** an HEVC stream states that 1 picture can come before one that is shown earlier and 2 do, in a bare
  stream, a transport stream or MP4
- **THEN** decoding ends with an error that says that FFmpeg returns the pictures in another order

#### Scenario: Too few pictures stated to keep

- **WHEN** the same stream states 2 and that 4 pictures have to be kept, where it needs 5
- **THEN** decoding ends with the same error

#### Scenario: A count that cannot be read

- **WHEN** a frame comes back whose slice header ends before its picture order count
- **THEN** decoding ends with an error that says that the order of the pictures cannot be read

#### Scenario: The right numbers

- **WHEN** the same stream states the numbers it needs
- **THEN** all 24 frames are yielded in the order they are shown in

### Requirement: The pictures of a VVC stream in the order they are shown in

The decoder SHALL end the decoding, as for a layout it does not read, at a frame of a VVC stream that FFmpeg
returns after one that is shown later or has the same picture order count, or whose own count FFmpeg does not
log, and where FFmpeg overlooks the end of a sequence. Why:
`docs/adr/0620-the-pictures-of-a-vvc-stream-are-held-against-the-order-counts-ffmpeg-logs.md`.

#### Scenario: Too few pictures stated out of order

- **WHEN** a VVC stream states that 3 pictures can come before one that is shown earlier and 5 do, in a transport
  stream with a time for its first picture alone or in MP4
- **THEN** decoding ends with an error that says that FFmpeg returns the pictures of a VVC stream in another
  order than they are shown in

#### Scenario: Right headers

- **WHEN** a VVC stream states that 5 pictures can come before one that is shown earlier and 5 do
- **THEN** every frame is yielded

#### Scenario: A new sequence

- **WHEN** the picture order counts of a VVC stream start again at an IDR picture
- **THEN** every frame is yielded

#### Scenario: An end of a sequence that FFmpeg overlooks

- **WHEN** a sequence of a VVC stream ends in the packet before a clean random access picture
- **THEN** decoding ends with an error that says that FFmpeg overlooks the end of the sequence

### Requirement: The pictures of a VVC stream that FFmpeg does not return

The notes of a VVC video SHALL give as left out at the start the pictures before the recovery point of a gradual
decoding refresh that starts the stream, and the leading pictures FFmpeg leaves out of the random access picture that
starts it. They SHALL give every other picture that FFmpeg returned no frame for as dropped, as for an HEVC video, also
one marked as not to be shown. Why:
`docs/adr/0625-the-pictures-of-a-vvc-stream-that-ffmpeg-does-not-return-are-counted.md`.

#### Scenario: A sequence that says to leave out what waits

- **WHEN** a VVC stream of 24 pictures comes twice, 5 of them wait to be shown at the join, one with the order count of
  the first picture of the second half, and that picture says not to output them
- **THEN** 44 frames are yielded, and the notes give 4 dropped pictures at 1 place, at the time of the 21st frame

#### Scenario: A clean random access picture after the end of a sequence

- **WHEN** a clean random access picture that starts a sequence inside the stream has 15 leading pictures that can be
  predicted from pictures before it
- **THEN** the notes give 15 dropped pictures at 1 place

#### Scenario: A later sequence that starts at a gradual decoding refresh picture

- **WHEN** a sequence inside a VVC stream starts at a gradual decoding refresh picture, and 2 pictures come before its
  recovery point
- **THEN** the notes give 2 dropped pictures at 1 place as soon as its first frame is yielded

#### Scenario: A stream that starts at a clean random access picture

- **WHEN** a VVC stream starts at that picture
- **THEN** 2 of its 17 pictures are yielded, and the notes give 15 leading pictures and no dropped ones

#### Scenario: A stream that starts at a gradual decoding refresh picture

- **WHEN** a VVC stream starts at a gradual decoding refresh picture whose recovery point is the 17th picture
- **THEN** 1 frame is yielded, and the notes give 16 pictures before the recovery point and no dropped ones

#### Scenario: A whole VVC stream

- **WHEN** every picture of a VVC stream comes back
- **THEN** the notes give no picture as left out or dropped

### Requirement: JPEG 2000 with whole chroma outside MXF

In a container other than MXF, the decoder SHALL yield a JPEG 2000 picture whose three components have
one size only as what its file says they are: the JP2 header of the packet, else the one of the sample
description, else a matrix of R'G'B'. It SHALL refuse a picture that none of them describes or that
FFmpeg decoded as something else. Why:
`docs/adr/0561-jpeg-2000-with-whole-chroma-needs-a-file-that-says-what-it-is.md`.

#### Scenario: A header in each packet

- **WHEN** a MOV file holds JPEG 2000 with whole chroma whose packets start with a JP2 header, as FFmpeg
  writes it
- **THEN** the frames are Y'CbCr or R'G'B', as the header names, with the levels they were coded with

#### Scenario: A header in the sample description

- **WHEN** a Motion JPEG 2000 file of GStreamer has its only JP2 header in the sample description
- **THEN** the frames are Y'CbCr or R'G'B', as the header names, with the levels they were coded with

#### Scenario: No header

- **WHEN** a MOV, Matroska or AVI file holds bare code streams with whole chroma and states no matrix
- **THEN** decoding ends with an error that says seizurecheck cannot tell the colours, and no frame is
  yielded

#### Scenario: The matrix of R'G'B'

- **WHEN** a Matroska file states the matrix of R'G'B' beside bare code streams
- **THEN** the frames are R'G'B'

#### Scenario: Another header partway

- **WHEN** the first packets name R'G'B' and a later one names Y'CbCr
- **THEN** decoding ends with an error at the first packet that names Y'CbCr

#### Scenario: A matrix against the header

- **WHEN** the JP2 header of a packet names R'G'B' and the file states a matrix of Y'CbCr
- **THEN** decoding ends with an error that says seizurecheck cannot tell the colours

### Requirement: JPEG 2000 headers that FFmpeg does not apply

In a container other than MXF, the decoder SHALL refuse a JPEG 2000 picture that goes by a JP2 header
which FFmpeg can apply wrongly: one that gives the channels another order or kind, one with a palette,
or one of several headers for a track. In every container it SHALL refuse a picture that FFmpeg decoded
with a palette. Why: `docs/adr/0561-jpeg-2000-with-whole-chroma-needs-a-file-that-says-what-it-is.md`.

#### Scenario: Two sample descriptions

- **WHEN** a Motion JPEG 2000 track has two sample descriptions and its packets have no header
- **THEN** decoding ends with an error that says seizurecheck cannot tell the colours, and no frame is
  yielded

#### Scenario: A palette

- **WHEN** the JP2 header of a packet or a track holds a palette
- **THEN** decoding ends with an error that says seizurecheck cannot tell the colours

#### Scenario: Another order of the channels

- **WHEN** a JP2 header of a packet or a track says that the first channel is blue or opacity
- **THEN** decoding ends with an error that says seizurecheck cannot tell the colours

### Requirement: Pictures of another size

The decoder SHALL bring a picture that is smaller than its frames and has their shape, up to 1 part in 100,
to their size in one step, by repeating whole columns and rows. At a larger one it SHALL end with an error
that names the size in square pixels, and it SHALL read a file at a size it is given. Unless told how pictures of
another shape fill the frames, it SHALL end at any other change of the size. The record is ADR 0563.

#### Scenario: Columns one pixel wide

- **WHEN** columns that are black and white in turn go from 96 by 72 pixels to 64 by 48
- **THEN** each enlarged row has as many white pixels as black ones, to within one column, and no column is grey

#### Scenario: A picture that grows

- **WHEN** four pictures of 64 by 48 pixels come before four of 96 by 72
- **THEN** four frames are yielded, and then an error that names 96 by 72
- **AND** a second reading at 96 by 72 yields eight frames, of which the first four are enlarged

#### Scenario: A larger picture whose pixels are not square

- **WHEN** pictures of 480 by 270 square pixels come before ones of 640 by 540 pixels of 3:2
- **THEN** decoding ends with an error that names 960 by 540
- **AND** a second reading at that size shows each column of the first pictures twice

#### Scenario: Another shape

- **WHEN** pictures of 64 by 48 pixels come before ones of 96 by 64
- **THEN** decoding ends with an error that says the shape of the picture changes

#### Scenario: An interlaced picture that grows

- **WHEN** interlaced pictures of 64 by 64 pixels come before ones of 96 by 96, or the track of progressive
  ones states a field order
- **THEN** a second reading at the larger size yields every frame, enlarged as a progressive one is

#### Scenario: A video without colour tags goes from SD to HD

- **WHEN** a video without colour tags goes from 480 to 720 lines
- **THEN** a reading at 720 lines gives every frame in the colours of the first pictures, and names the parts
  read as BT.601 and as BT.709

#### Scenario: An ICC profile beside pictures that go from SD to HD

- **WHEN** a MOV video without colour tags has a Display P3 profile, and its pictures grow from 480 to 720 lines
- **THEN** both parts have the primaries and the transfer function of the profile, and each has the matrix its
  height decides

#### Scenario: A later picture states pixels that are not square

- **WHEN** larger JPEG pictures state in their headers that their pixels are not square
- **THEN** decoding ends with an error that says so

#### Scenario: A reason to refuse the file comes before the size changes

- **WHEN** eight pictures of one size, of which the last four have another pixel shape than the first four,
  come before smaller ones
- **THEN** eight frames are yielded and then an error that says why

#### Scenario: Another reason to refuse the file where the shape changes

- **WHEN** the shape changes after pictures of the first size that state in their headers that their pixels are
  not square
- **THEN** the error names that reason and not the shape

### Requirement: Repeated rows and columns keep the share of single ones

Where the decoder repeats whole rows or columns, it SHALL show each stored one as many times as the others or
once more, and near its place. It SHALL choose those shown once more so that every second stored row, and every
third up to every eighth, keeps nearly the share of the picture that it has as stored, and columns alike.
The pattern check SHALL read the picture in which each pixel is the stored one under its centre. This is an
interpretation, recorded in ADR 0612.

#### Scenario: A flash in every second row before larger pictures

- **WHEN** every second row of the top 60 % of a picture of 1280 by 720 pixels flashes ten times a second for
  two seconds, and pictures of 1920 by 1080 follow
- **THEN** ITU-R BT.1702-3 gives a fail for a flash over 30 % of the picture

#### Scenario: A flash in every second column of pixels of 3:2

- **WHEN** every second column of the top 60 % of a picture of 1280 by 1080 pixels of 3:2 does so
- **THEN** ITU-R BT.1702-3 gives a fail for a flash over 30 % of the picture

#### Scenario: Fine stripes in pixels of 4:3

- **WHEN** a picture of 1440 by 1080 pixels of 4:3 is full of stripes of two light columns and a dark one, with
  the first, the second or the third of each three columns dark
- **THEN** ITU-R BT.1702-3 gives a fail for a stationary pattern in each of the three

#### Scenario: Fine stripes that slant

- **WHEN** a picture of 360 by 270 pixels of 4:3 is full of stripes that slant, three light and three dark ones in
  every ten pixels of a row, or a picture of 320 by 180 pixels full of stripes that slant by a pixel from row to
  row comes before larger pictures
- **THEN** ITU-R BT.1702-3 gives a fail for a stationary pattern

### Requirement: Pictures of several shapes

The decoder SHALL find the sizes of the pictures of a file. Where the caller gives a frame size and says how
pictures of another shape fill it, the decoder SHALL either make each picture as large as the frame holds with
black beside it, or stretch it to fill the frame. Both SHALL repeat whole columns and rows, and SHALL yield the
same frames at the same times. The record is ADR 0613.

#### Scenario: Pictures with black beside them

- **WHEN** four pictures of 64 by 48 pixels and four of 96 by 64 are fitted into frames of 113 by 64
- **THEN** eight frames are yielded, with pictures 85 and 96 pixels wide in the middle, and black beside them

#### Scenario: Stretched pictures

- **WHEN** the same pictures are stretched to frames of 113 by 64
- **THEN** the same eight frames are yielded at the same times, and each picture fills its frame

### Requirement: Pictures in other colours

The decoder SHALL give every frame in the colours of the first picture, or in ones the caller names. It SHALL
convert a picture stored in others, keep the light of each pixel, and name the parts of the video. It SHALL end
with an error where the transfer function changes, the primaries change outside SDR video, the matrix cannot be
converted, or the tags change in another codec than H.264, HEVC, AV1 and MPEG-4 Part 2. The record is ADR 0614.

#### Scenario: A video in two colour descriptions

- **WHEN** three pictures stored in BT.709 and three stored in BT.601 are read once in each of the two
- **THEN** each reading yields six frames at the same times, and the three stored in its description keep every
  sample

#### Scenario: A container that states the first colours

- **WHEN** a Matroska file states BT.709 for such an H.264 stream
- **THEN** three frames are yielded and then an error that the container and the stream describe the colours
  differently

#### Scenario: From SDR to HDR

- **WHEN** a video goes from BT.709 to BT.2020 with the PQ transfer function
- **THEN** decoding ends with an error that says the transfer function changes

#### Scenario: Interlaced video

- **WHEN** the colour tags of an interlaced video change
- **THEN** every frame is yielded in the colours of the first picture

### Requirement: A stream FFmpeg decodes with a parameter set it made up

Where the first slice of an H.264 stream uses a sequence parameter set FFmpeg made up, the decoder SHALL
take the frames' colours from the tags of the container and, for those it does not state, from the rule
for files without colour tags. It SHALL not read the video where the container states the full range or an
alternative transfer characteristics message names a transfer function.
Why: `docs/adr/0505-avc-intra-without-parameter-sets-is-read-as-a-stream-without-colour-tags.md`.

#### Scenario: A container that states no range

- **WHEN** an AVC-Intra stream without parameter sets, 960 by 720 pixels, in a MOV or an MXF file that
  states no colours is decoded
- **THEN** its three frames have the narrow range and BT.709, and the file is reported as one that states
  no colours

#### Scenario: A container that states the narrow range

- **WHEN** the descriptor of an MXF file states the levels 64, 940 and 897 over such a stream
- **THEN** its three frames have the narrow range, which is marked as stated

#### Scenario: A container that states the full range

- **WHEN** the descriptor of an MXF file states the levels 0, 1023 and 1024 over such a stream, or the
  `colr` box of an MP4 file that the ffmpeg program copied from one states the full range
- **THEN** decoding ends before the first frame with an error that says that the container does not show
  the range of the picture

#### Scenario: Several decoder threads

- **WHEN** such a stream is decoded on one thread and on four
- **THEN** both give the same frames and the same colours

### Requirement: AVC-Intra whose own set states the full range

Where the set of the first slice is the stream's own and states the full range, and the stream is
AVC-Intra by its MOV sample entry, its MXF label or a set equal to one FFmpeg makes up, the decoder SHALL
take the range from the container, or the narrow range where it states none. It SHALL not read the video
where the container states the full range. Why:
`docs/adr/0506-the-full-range-an-avc-intra-stream-states-is-not-followed.md`.

#### Scenario: A container that states no range

- **WHEN** an AVC-Intra stream whose own set states the full range is decoded from a MOV file, or from an
  MXF file with the label of AVC-Intra class 50, that states no range
- **THEN** its frames have the narrow range, which is not marked as stated

#### Scenario: A set of FFmpeg's table in a container that does not name the format

- **WHEN** a transport stream carries AVC-Intra with a set equal to one FFmpeg makes up
- **THEN** its frames have the narrow range, and the BT.709 of the set is marked as stated

#### Scenario: A container that states the narrow range

- **WHEN** the descriptor of an MXF file states the levels 64, 940 and 897 over such a stream
- **THEN** its frames have the narrow range, which is marked as stated

#### Scenario: A container that states the full range

- **WHEN** the descriptor of an MXF file states the levels 0, 1023 and 1024 over such a stream
- **THEN** decoding ends before the first frame with an error that says that the container does not show the
  range of the picture

#### Scenario: Another intra stream that states the full range

- **WHEN** the same stream is decoded from an MXF file with the label of the High 10 Intra profile
- **THEN** its frames have the full range, which is marked as stated

### Requirement: AVC-Intra whose stated colours change partway

Where later pictures of an AVC-Intra stream state other colours or have another size than the first, the
decoder SHALL give each of them the range that the requirement "AVC-Intra whose own set states the full
range" gives the first, after a seek too. A stream whose sets state two ranges SHALL get the error of any
H.264 stream whose sets do. Why:
`docs/adr/0506-the-full-range-an-avc-intra-stream-states-is-not-followed.md`.

#### Scenario: Two colour descriptions under the full range

- **WHEN** the sets of an AVC-Intra stream state BT.709 for three pictures and BT.601 for the next three,
  all with the full range, and the container states no range
- **THEN** the video has two parts, one in each description, both with the narrow range

#### Scenario: A seek into the second part

- **WHEN** a reader of that file seeks to its fifth picture for a replay
- **THEN** the frame is the one that a reader from the start gives

#### Scenario: Smaller pictures under the full range

- **WHEN** the pictures of an AVC-Intra stream get smaller partway, and all its sets state the full range and
  BT.709
- **THEN** the video has one part, with the narrow range

#### Scenario: The full range from a later picture on

- **WHEN** the sets of an AVC-Intra stream state the narrow range for three pictures and the full range for
  the next three
- **THEN** decoding ends with an error that names both descriptions

### Requirement: Frame times of MPEG-2 video in ASF

Where the ASF count finds one increasing time per MPEG-2 picture, each a whole frame, the decoder SHALL
use those times in order for the frames it shows. A media object without a picture SHALL take no time,
and each object SHALL give only one. Where the steps between the times differ by more than 1 ms, the
decoder SHALL do so only if the video starts with an I picture after a sequence header and holds no B
picture. Otherwise it SHALL keep FFmpeg's times.

#### Scenario: A complete video at 25 frames per second

- **WHEN** an ASF file holds 50 MPEG-2 pictures at 0, 40, 80 ms and so on to 1,960 ms,
  including when objects span packets or an object of zero stuffing comes first
- **THEN** the first frame lasts 40 ms, each following frame lasts 40 ms, the last ends at
  2,000 ms and no slot is empty

#### Scenario: A picture missing within the video

- **WHEN** the file holds the pictures at 0, 40, 80, 120, 160, 240, 280 and 320 ms
- **THEN** only the slot at 200 ms is empty

#### Scenario: B pictures shown before a reference picture

- **WHEN** nine MPEG-2 pictures with B pictures have increasing object times from 0 to
  320 ms in steps of 40 ms
- **THEN** the frames in display order start at 0, 40, 80, 120, 160, 200, 240, 280 and 320 ms

#### Scenario: The fields of a frame stored as two pictures

- **WHEN** the file holds 20 field pictures 20 ms apart, which FFmpeg joins into 10 frames
- **THEN** the frames keep FFmpeg's times

#### Scenario: A cut that starts in an open group

- **WHEN** the file holds 12 pictures from 240 ms on, 40 ms apart, and the decoder leaves out the two B
  pictures after the first
- **THEN** the 10 frames start at 240, 280, 320 ms and so on, and no slot is empty

#### Scenario: A cut with uneven times

- **WHEN** the file holds 12 pictures at 0, 1, 2, 20, 60 ms and so on, and the decoder leaves out the
  two B pictures after the first
- **THEN** the frames start at 0, 60, 100, 140 ms and so on, as FFmpeg times them, and decoding ends
  with an error at the last frame, for which FFmpeg gives no time

### Requirement: Bytes after the last box of an MP4 file without fragments

Where the movie box of an MP4 or MOV file holds no Movie Extends Box and no Movie Fragment Box follows it, bytes after
the last box that form no box SHALL change neither the frames nor their times, with an edit list or without one. A file
with a Movie Fragment Box after its movie box SHALL count as fragmented. Why:
`docs/adr/0734-bytes-after-the-last-box-of-an-mp4-file-are-left-alone.md`.

#### Scenario: Zero bytes or text after the last box

- **WHEN** 4 zero bytes or a line of text follow the last box of a video of 18 frames without fragments whose edit
  list starts halfway through its first frame
- **THEN** the 18 frames and their times are those of the file without these bytes

#### Scenario: Text after the last box of a fragmented file

- **WHEN** a line of text follows the last box of a fragmented video of 18 frames with an edit list
- **THEN** decoding ends with a damage error that names the byte where the text starts

### Requirement: A cut inside the media data of an MP4 file without fragments

Decoding SHALL end with a damage error where a media data box after the movie box of an MP4 or MOV file without
fragments does not fit in the file, also when the file holds every picture. Why:
`docs/adr/0734-bytes-after-the-last-box-of-an-mp4-file-are-left-alone.md`.

#### Scenario: A cut in the sound after the last picture

- **WHEN** a video of 9 frames with sound and its movie box first is cut in the sound after its last picture, with an
  edit list or without one
- **THEN** decoding ends with a damage error that names the media data box, its size and the bytes that are left

#### Scenario: A cut at or in the last picture

- **WHEN** such a file is cut before its last picture or in it, with an edit list or without one
- **THEN** opening fails with an error that says the index places a frame beyond the end of the file

### Requirement: A cut file with boxes that cannot be read

Where the container shows that a file is cut and the decoder cannot read the edit list, the sample table, the sample
descriptions or the colours in its boxes, opening SHALL fail with a damage error that names what cannot be read and
the cut. A cut file whose boxes can be read SHALL yield the frames before the cut with the times of its edit list. Why:
`docs/adr/0735-a-cut-file-with-boxes-seizurecheck-cannot-read-does-not-open.md`.

#### Scenario: An edit list that cannot be read

- **WHEN** an MP4 file, with fragments or without, is cut in the sound after its last picture, and its edit list box
  states 2 edits and holds 1
- **THEN** opening fails with a damage error that names the edit list box and the media data box that does not fit

#### Scenario: A time range before the cut

- **WHEN** the command checks only a range of such a file that ends before the cut
- **THEN** it gives no verdict

#### Scenario: An edit list that can be read

- **WHEN** the edit list box of such a file is whole and its edit starts 1 s into the media
- **THEN** the frame at 1 s is yielded at 0, and the later frames follow it until decoding ends with a damage error

### Requirement: Fragments behind a box that does not fit

In a fragmented file with an edit list, the decoder SHALL also search the fragments behind the start of a top-level box
that does not fit for a negative composition offset. Opening SHALL fail where one has such an offset or cannot be
read. Why: `docs/adr/0735-a-cut-file-with-boxes-seizurecheck-cannot-read-does-not-open.md`.

#### Scenario: A cut inside a fragment's header

- **WHEN** a fragmented file with an edit list is cut in the Movie Fragment Box of a later fragment, before
  what that box holds on the video track
- **THEN** opening fails with a damage error that names that box

### Requirement: A track outside the movie box

Opening SHALL fail where the movie box of an MP4 or MOV file does not hold the track the video is read from, unless the
video is the picture of a still image that no track holds. Why:
`docs/adr/0735-a-cut-file-with-boxes-seizurecheck-cannot-read-does-not-open.md`.

#### Scenario: A movie box that ends before its track

- **WHEN** the movie box of a video with an edit list states a size of 8 bytes, in a whole file or in one cut in the
  sound after its last picture
- **THEN** opening fails with an error that names the track, before any frame

### Requirement: Fragments with negative composition offsets of different sizes

In a fragmented MP4 or MOV file, the frames SHALL be as far apart as their composition times in the boxes of the file,
and an edit list SHALL apply to these times, however the largest negative composition offset grows within the video.
Where the boxes do not tell by how much FFmpeg moved a frame, the decoder SHALL end with an error that names the cause.
Why: `docs/adr/0736-the-shift-ffmpeg-adds-to-a-part-of-the-frame-times-is-taken-out.md`.

#### Scenario: Offsets that grow in a file with an index

- **WHEN** a video of 150 frames at 25 frames per second has an index of all its fragments, and the largest negative
  offset is no frame in the first fragment and two in the second, or grows by one frame twice, or from one frame to two
- **THEN** frame n starts 40 n ms after the first, the last ends at 6 s and no slot is empty

#### Scenario: An index before each fragment

- **WHEN** such a video has an index of its own before each fragment
- **THEN** its frames have the same times

#### Scenario: Pictures in the sample table

- **WHEN** the movie box of such a video holds its first pictures, and they or those of the fragments have negative
  offsets
- **THEN** its frames have the same times, with an index and without one

#### Scenario: Pictures in the sample table and an edit list

- **WHEN** the movie box of such a video holds its first pictures with negative offsets, and its edit list shows the whole
  video, shows it after an empty edit, starts inside a frame, or leaves out frames in the middle
- **THEN** its frames have the times that the edit list gives the same pictures without fragments, and no slot is empty

#### Scenario: A time range across the place where the offsets grow

- **WHEN** the command checks such a video from 0.04 s to 1 s, or only to 1.04 s
- **THEN** its report gives the verdicts and times of the same pictures without fragments

#### Scenario: Equal offsets

- **WHEN** all fragments have the same largest negative offset, or the file has no index and no pictures in its sample
  table
- **THEN** the frame times are those FFmpeg gives

#### Scenario: Damage the correction does not need

- **WHEN** a fragment after pictures in the sample table states no decoding time, and no picture of the
  video has a negative offset
- **THEN** the video opens and the frame times are those FFmpeg gives

#### Scenario: Pictures FFmpeg leaves out

- **WHEN** FFmpeg marks pictures of a video with growing offsets to be left out, because it takes the times of the
  fragments from the `mfra` box after a mark of the Anevia packager and they then overlap
- **THEN** there is no verdict and the message says that fragments overlap

#### Scenario: A damaged fragment header in a file with an index

- **WHEN** the header of a `moof` box in a file with an index of all its fragments states a size of 4 bytes, and the
  command checks the file whole or with `--to`
- **THEN** there is no verdict and the message names the box

#### Scenario: Boxes that contradict each other

- **WHEN** two runs of the video track in an indexed file with growing offsets place their pictures at the same bytes
- **THEN** opening fails with an error that names them
