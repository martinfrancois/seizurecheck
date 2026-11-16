## MODIFIED Requirements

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
