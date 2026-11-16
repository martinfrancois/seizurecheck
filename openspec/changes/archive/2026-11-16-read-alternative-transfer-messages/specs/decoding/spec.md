## ADDED Requirements

### Requirement: Alternative transfer characteristics messages

The decoder SHALL read an H.264 or HEVC video with the transfer function of its alternative
transfer characteristics messages only where every part FFmpeg reads on its own comes after a
message that names the same transfer function, and SHALL end with an error that it does not read
any other video with such a message. Why:
`docs/adr/0197-a-stream-gets-a-verdict-on-its-alternative-transfer-function-only-where-every-part-carries-it.md`.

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

- **WHEN** an H.264 stream carries the message in the packets of its key frames and not in the
  others
- **THEN** decoding ends with an error that it does not read the video
