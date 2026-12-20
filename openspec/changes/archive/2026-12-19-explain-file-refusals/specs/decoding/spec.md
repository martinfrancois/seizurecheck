## MODIFIED Requirements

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
- **THEN** there is no verdict, and the reason includes "unsupported transfer function smpte428"
- **WHEN** the value is 99,901 or 100,099
- **THEN** there is no verdict, and the reason includes "unsupported transfer function linear"

## ADDED Requirements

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
