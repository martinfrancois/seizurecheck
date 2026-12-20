## ADDED Requirements

### Requirement: The field model checks H.264 picture times in an MPEG transport stream

For interlaced H.264 frame pictures in an MPEG transport stream, the field model SHALL
use the presentation time in each picture's packetised elementary stream header and
the interval of two clock ticks from its active sequence parameter set. Each picture
SHALL have its own stated time. In display order those times SHALL be one whole
picture interval apart. Refer to ADR 0425.

#### Scenario: A strobe in an H.264 broadcast recording

- **GIVEN** 24 flashes a second sampled at 50 fields a second and woven into 25 H.264
  frames a second with matching times in an MPEG transport stream
- **WHEN** the command checks the file
- **THEN** ITU-R BT.1702-3 and Ofcom fail on a luminance flash found in the fields

#### Scenario: The stream sends pictures out of display order

- **GIVEN** interlaced H.264 frame pictures with B pictures and a time on each picture
- **WHEN** the field model measures the file
- **THEN** each picture contributes two samples in display order at half the stated interval

#### Scenario: The stream omits a picture time

- **GIVEN** an H.264 transport stream with a missing presentation time
- **WHEN** the command checks the file
- **THEN** the field measurement stops and reports the missing time
- **AND** the command measures the frames to the end and keeps any earlier field failure

#### Scenario: The parser fills a missing time from a picture timing message

- **GIVEN** ten pictures at 25 Hz with the sixth PES time missing and a picture timing
  message from which FFmpeg reconstructs that time
- **WHEN** the model prepares the file
- **THEN** it keeps the first ten fields and stops at the sixth picture
- **AND** the frame check reads all ten pictures

#### Scenario: The stated interval disagrees with the pictures

- **GIVEN** an H.264 transport stream whose consecutive picture times disagree with
  the interval in the active sequence parameter set
- **WHEN** the field model encounters the disagreement
- **THEN** the report explains that the fields lack exact timing
- **AND** the frames still contribute their verdict

#### Scenario: A later picture repeats a time the decoder still holds

- **GIVEN** an H.264 transport stream whose sixth packet states the time of a P picture
  that the decoder has not yet shown, after a flash shown before both
- **WHEN** the command checks ITU-R BT.1702-3 and Ofcom with 1 or 20 threads
- **THEN** the field measurement stops at the first picture with the repeated time in
  display order and names the repeated time
- **AND** both rule sets fail on the earlier flash in the fields
