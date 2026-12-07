## ADDED Requirements

### Requirement: Dolby Vision whose base layer is compatible with nothing

The decoder SHALL refuse to open a video whose Dolby Vision configuration states a base layer
that is compatible with nothing (`dv_bl_signal_compatibility_id` 0), profile 5, or no base layer
in the stream, with an error that it does not read the video, which names Dolby Vision and the
profile. Any other Dolby Vision video SHALL be read by the colour description of its stream. Why:
`docs/adr/0342-a-dolby-vision-video-whose-base-layer-is-compatible-with-nothing-gets-no-verdict.md`.

#### Scenario: Profile 5 in MP4

- **WHEN** `unproven-dolby-vision-profile-5.mp4`, whose `dvcC` box states profile 5 and the
  compatibility 0, is opened
- **THEN** opening ends with an error that it does not read the video, which names Dolby Vision
  profile 5, and no frame is yielded

#### Scenario: Profile 5 in Matroska

- **WHEN** `unproven-dolby-vision-profile-5.mkv`, whose block addition mapping states the same
  configuration, is opened
- **THEN** opening ends with the same error

#### Scenario: A base layer that is HDR10

- **WHEN** `dolby-vision-profile-8-hdr10.mp4` or `dolby-vision-profile-8-hdr10.mkv`, whose
  configuration states profile 8 and the compatibility 1, is decoded
- **THEN** its three frames are yielded with BT.2020, PQ and the narrow range, as the stream
  states them, and equal the source

#### Scenario: Another profile with the compatibility 0

- **WHEN** `unproven-dolby-vision-profile-8-compatible-with-nothing.mp4`, whose configuration
  states profile 8 and the compatibility 0, is opened
- **THEN** opening ends with the error for a base layer compatible with nothing, which names
  profile 8

#### Scenario: Profile 5 with another compatibility

- **WHEN** `unproven-dolby-vision-profile-5-with-hdr10.mp4`, whose configuration states profile 5
  and the compatibility 1, is opened, or a configuration states profile 5, a base layer in the
  stream and a compatibility from 2 to 15
- **THEN** opening ends with an error that the profile and the compatibility contradict each
  other

#### Scenario: A stream without a base layer

- **WHEN** `unproven-dolby-vision-without-a-base-layer.mp4`, whose configuration states profile
  8, the compatibility 1 and no base layer in the stream, is opened, or a configuration states no
  base layer in the stream with any profile and compatibility
- **THEN** opening ends with an error that the stream does not hold the pictures a player shows

#### Scenario: A base layer and an enhancement layer in one stream

- **WHEN** the configuration states profile 7, a base layer and an enhancement layer in the
  stream and the compatibility 6
- **THEN** the video is read

#### Scenario: A configuration that ends before the compatibility

- **WHEN** the configuration FFmpeg hands on has seven bytes or fewer
- **THEN** opening ends with an error that seizurecheck cannot read the Dolby Vision
  configuration

#### Scenario: A configuration that ends with the compatibility

- **WHEN** the configuration FFmpeg hands on has eight bytes, the last of them the compatibility
  1, and states profile 8 and a base layer in the stream
- **THEN** the video is read
