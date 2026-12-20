## MODIFIED Requirements

### Requirement: A stated display gamma of 2.2 is a transfer function of its own

The decoder SHALL take transfer code 4 of ITU-T H.273 V4 (07/2024), 8.2, Table 3, an assumed
display gamma of 2.2, as content that states a display gamma of 2.2, and code 5, an assumed
display gamma of 2.8, as content that states a display gamma of 2.8, and mark the transfer
function as stated. FFmpeg gives code 4 to a PNG whose `gAMA` chunk states 1 / 2.2 and that has
no `cICP`, `iCCP` or `sRGB` chunk. Both are interpretations, recorded in ADR 0332 and ADR 0433.

#### Scenario: A file with transfer code 4

- **WHEN** a PNG stream whose pictures state transfer code 4 is opened
- **THEN** the colour description holds a stated display gamma of 2.2, R'G'B' and full range
- **AND** the transfer function is marked as stated

#### Scenario: A PNG with a `gAMA` chunk of 1 / 2.2 alone

- **WHEN** an animated PNG whose only colour chunk is `gAMA` with the value 45,455 is analysed
- **THEN** the report names the transfer function `bt470m`

#### Scenario: A file with transfer code 5

- **WHEN** a frame states transfer code 5
- **THEN** the colour description holds a stated display gamma of 2.8
- **AND** the report names the transfer function `bt470bg`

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
- **THEN** the report names the transfer function `bt470bg`
- **WHEN** the value is 38,363 or 38,561
- **THEN** there is no verdict, and the reason includes "unsupported transfer function smpte428"
- **WHEN** the value is 99,901 or 100,099
- **THEN** there is no verdict, and the reason includes "unsupported transfer function linear"

## ADDED Requirements

### Requirement: The frames can be given another transfer function

The decoder SHALL give every frame the transfer function a caller names in its options in place
of the one the file states or the default, and SHALL keep the stated transfer function in what it
reports of the file. The command uses it to measure the same pictures on another display. This is
recorded in ADR 0433.

#### Scenario: A PNG that states a gamma of 2.2 read as SDR video

- **WHEN** an animated PNG with a `gAMA` chunk of 45,455 is opened with the transfer function of
  SDR video named in the options
- **THEN** every frame holds SDR video
- **AND** the stated transfer function is still a display gamma of 2.2
