# command-line

## MODIFIED Requirements

### Requirement: What the verdicts rest on, in the summary

After the rule sets the summary SHALL give, each as a value after its label, what about the file
the verdicts do not cover, such as other video streams, under "Note", the viewing condition where a
verdict depends on it under "Screen", and what seizurecheck does not check yet under "Not
checked". The summary SHALL leave the interpretations and their count to the reports.

#### Scenario: What a pass does not cover

- **WHEN** any video is checked
- **THEN** the value labelled "Not checked" starts with "some flashes on an object that moves across
  the picture" and ends with "; a pass says nothing about them"

#### Scenario: An interlaced file

- **WHEN** a video whose frames hold two interlaced fields is checked and the field model does
  not measure its fields to the end
- **THEN** the same value also names flashes between the two fields of an interlaced frame

#### Scenario: An interlaced file measured as fields to the end

- **WHEN** a video whose frames hold two interlaced fields is checked and the field model
  measures its fields to the end
- **THEN** the same value does not name flashes between the two fields of an interlaced frame
- **AND** "Note" says that the file was measured as frames and as fields and that the fields
  assume how a player shows them

#### Scenario: A container that states the other field order

- **WHEN** the fields of an interlaced file are measured top field first and its MOV, MP4 or MXF
  track states the bottom field first
- **THEN** the same value also names "flashes when a player shows the bottom field first as the
  container states (the fields were measured top field first)"

#### Scenario: The interpretations

- **WHEN** a grey video that never changes is checked under every rule set
- **THEN** the summary neither lists nor counts the interpretations, and the reports list each,
  the JSON report with its lenient reading

#### Scenario: The evidence notes

- **WHEN** a video fails ITU-R BT.1702-3 on luminance flashes alone
- **THEN** the HTML and JSON reports hold its evidence notes, such as the one on the red
  distance, and the summary does not

#### Scenario: A frame missing from the grid

- **WHEN** an H.264 video at 25 frames per second lacks the frame at 0.2 s
- **THEN** a value labelled "Note" gives the note about the empty slot
