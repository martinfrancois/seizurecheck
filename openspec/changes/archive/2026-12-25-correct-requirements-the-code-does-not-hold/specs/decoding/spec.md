## ADDED Requirements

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

## MODIFIED Requirements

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
