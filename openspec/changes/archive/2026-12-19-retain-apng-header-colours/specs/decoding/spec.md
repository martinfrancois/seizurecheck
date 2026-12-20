## ADDED Requirements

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
decoder SHALL recognise the exact Compact ICC Profiles sRGB v4 and Display P3 v4
profiles identified in ADR 0424. It SHALL use full-range RGB and the sRGB curve
with BT.709 or P3-D65 primaries respectively. For any other such profile it SHALL
give no verdict and name the profile. A usable `cICP` chunk takes precedence.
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

## MODIFIED Requirements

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

- **WHEN** an animated PNG has the Compact sRGB v4 profile and a `gAMA` chunk of 55,556
- **THEN** the command reports the stated sRGB transfer function and BT.709 primaries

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

For a PNG whose only colour chunk is `gAMA` before the picture data, the decoder SHALL
use the first frame's transfer tag without copying FFmpeg's ranges. FFmpeg 9.0.3 gives a
tag for 45,356 to 45,554, 35,615 to 35,813, 38,363 to 38,561 and 99,901 to 100,099.
The decoder SHALL measure the first two ranges and refuse the last two by transfer
function name. Other nonzero values get no verdict.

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
