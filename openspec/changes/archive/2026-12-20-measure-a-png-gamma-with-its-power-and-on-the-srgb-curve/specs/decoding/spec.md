## MODIFIED Requirements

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

## REMOVED Requirements

### Requirement: A PNG that states a gamma FFmpeg names no transfer function for

**Reason**: ADR 0441 measures such a file with the power it states and on the sRGB curve, so the
decoder no longer refuses it. The requirement "A PNG that states a gamma carries it" takes its
place.

**Migration**: A file that got no verdict for its gamma now gets one. A script that waited for
exit code 2 on such a file gets 0 or 1.

### Requirement: The transfer tag of a PNG frame decides which `gAMA` values are measured

**Reason**: Every value but those FFmpeg refuses by name is measured now. The requirement "The
transfer tag of a PNG frame decides which `gAMA` values are refused" takes its place.

**Migration**: None; the refusals by name stay.

## ADDED Requirements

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
