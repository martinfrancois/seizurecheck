## ADDED Requirements

### Requirement: A PNG that states a gamma FFmpeg names no transfer function for

The decoder SHALL read the `gAMA` chunks before the picture data of a PNG picture, and of the
first frame of an animated PNG on both sides of its first `fcTL` chunk. When one such chunk has
a value other than 0, no `iCCP` chunk stands there, and a frame carries no transfer tag, the
decoder MUST end with an error that it does not read the file, with the gamma to five decimal
places in the reason. ADR 0346 records this interpretation.

#### Scenario: A `gAMA` chunk of 1 / 1.8

- **WHEN** an animated PNG whose only colour chunk is `gAMA` with the value 55,556 is decoded
- **THEN** decoding ends at the first frame with the reason "the gAMA chunk of the PNG states a
  gamma of 0.55556, and FFmpeg gives the frames no transfer function to measure it with"
- **AND** no frame is yielded

#### Scenario: The chunk after the first `fcTL` chunk

- **WHEN** an animated PNG has that chunk between its first `fcTL` chunk and its picture data
- **THEN** decoding ends at the first frame with the same reason

#### Scenario: A still picture

- **WHEN** a PNG file with one picture has that chunk before its picture data
- **THEN** decoding ends at the first frame with the same reason

#### Scenario: The chunk after a `PLTE` chunk

- **WHEN** an animated PNG has that chunk after a `PLTE` chunk and before its picture data
- **THEN** there is no verdict, and the reason names the gamma 0.55556

#### Scenario: A `gAMA` chunk of 0

- **WHEN** an animated PNG whose only colour chunk is `gAMA` with the value 0 is opened
- **THEN** the colour description is sRGB primaries and transfer in full range, and the transfer
  function is not marked as stated

#### Scenario: An `sRGB` chunk beside the `gAMA` chunk

- **WHEN** an animated PNG has an `sRGB` chunk and a `gAMA` chunk with the value 55,556
- **THEN** the report names the transfer function `iec61966-2-1`

#### Scenario: An `iCCP` chunk beside the `gAMA` chunk

- **WHEN** an animated PNG has an `iCCP` chunk that decompresses and a `gAMA` chunk with the
  value 55,556
- **THEN** the file is read as one without colour tags

#### Scenario: A `cICP` chunk that names no transfer function

- **WHEN** an animated PNG has a `cICP` chunk with transfer code 2, or with the code 200 that
  FFmpeg does not know, and a `gAMA` chunk with the value 55,556
- **THEN** there is no verdict, and the reason names the gamma 0.55556

#### Scenario: Such a `cICP` chunk beside a value FFmpeg has a tag for

- **WHEN** an animated PNG has a `cICP` chunk with transfer code 2 and a `gAMA` chunk with the
  value 45,455
- **THEN** there is no verdict, and the reason names the gamma 0.45455

#### Scenario: A `gAMA` chunk after the picture data

- **WHEN** a PNG picture has its only `gAMA` chunk after its first `IDAT` chunk
- **THEN** the picture states no gamma

### Requirement: The transfer tag of a PNG frame decides which `gAMA` values are measured

The decoder SHALL follow the transfer tag FFmpeg gives a PNG frame and hold no copy of the
ranges of `gAMA` values FFmpeg 9.0.3 has a tag for: 45,356 to 45,554, 35,615 to 35,813, 38,363
to 38,561 and 99,901 to 100,099. In a PNG whose only colour chunk is `gAMA`, before its picture
data, a value in the first two is measured, one in the last two is refused by the name of its
transfer function, and any other value but 0 gets no verdict.

#### Scenario: The last value below the range of transfer code 4

- **WHEN** an animated PNG whose only colour chunk is `gAMA` with the value 45,355 is analysed
- **THEN** there is no verdict, and the reason names the gamma 0.45355

#### Scenario: The first value of the range of transfer code 4

- **WHEN** the value is 45,356
- **THEN** the report names the transfer function `bt470m`

#### Scenario: The last value of the range of transfer code 4

- **WHEN** the value is 45,554
- **THEN** the report names the transfer function `bt470m`

#### Scenario: The first value above the range of transfer code 4

- **WHEN** the value is 45,555
- **THEN** there is no verdict, and the reason names the gamma 0.45555

#### Scenario: The values beside the other three ranges

- **WHEN** the value is 35,614, 35,814, 38,362, 38,562, 99,900 or 100,100
- **THEN** there is no verdict, and the reason names that gamma

#### Scenario: The ends of the other three ranges

- **WHEN** the value is 35,615 or 35,813
- **THEN** the report names the transfer function `bt709`
- **WHEN** the value is 38,363 or 38,561
- **THEN** there is no verdict, and the reason is "unsupported transfer function smpte428"
- **WHEN** the value is 99,901 or 100,099
- **THEN** there is no verdict, and the reason is "unsupported transfer function linear"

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
- **THEN** the report names the transfer function `bt470m`

## MODIFIED Requirements

### Requirement: Missing colour tags

Except for absent primaries with FCC or YCgCo, absent transfer with matrix 10, and an absent
transfer tag on a PNG that states a gamma, the decoder SHALL fill missing properties and mark
them unstated. Y'CbCr defaults to SDR video, narrow range, BT.709 matrix above 576 lines and
BT.601 otherwise. R'G'B' defaults to sRGB and full range. ADRs 0042, 0075, 0279 and 0346 record
these interpretations.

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

For FCC, the decoder MUST refuse absent primaries rather than infer an unsupported historical
primary set or substitute BT.601. ADR 0260 narrows the interpretation of ADR 0075 for this case.

#### Scenario: FCC without primaries

- **WHEN** a generated FCC file states no primaries
- **THEN** opening fails with an error naming the absent primaries
- **AND** no frame is yielded

YCgCo MUST have supported stated primaries; its matrix alone supplies no primary set.
ADR 0275 narrows the missing-primary interpretation of ADR 0075 for this case.

#### Scenario: YCgCo without primaries

- **WHEN** a YCgCo file states no primaries
- **THEN** opening fails with an error naming the absent primaries and yields no frame

### Requirement: Headers of other codecs that describe the colours differently

The decoder SHALL end with an error that it does not read an AV1, MPEG-4 Part 2, PNG or Motion
JPEG video when a header that states its colours (a sequence header, a visual object header, the
colour chunks of a picture, the comment `CS=ITU601`) differs from the first or cannot be read as
far as the colours, and the error SHALL name both. Why:
`docs/adr/0196-frames-of-other-codecs-get-a-verdict-only-where-their-headers-describe-the-colours-alike.md`.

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

#### Scenario: MPEG-4 frames before the first visual object header

- **WHEN** an MPEG-4 Part 2 stream has frames before its first visual object header, and that
  header states colours
- **THEN** decoding ends with an error that it does not read the video
