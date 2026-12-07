## MODIFIED Requirements

### Requirement: Dolby Vision whose base layer is compatible with nothing

The decoder SHALL refuse to open a video whose Dolby Vision configuration states the
compatibility 0 (`dv_bl_signal_compatibility_id`), profile 5, or no base layer in the stream,
naming Dolby Vision and the profile, and a stream FFmpeg takes for the enhancement layer of two
tracks. Any other Dolby Vision video SHALL be read by its stream's colour description. Why:
`docs/adr/0342-a-dolby-vision-video-whose-base-layer-is-compatible-with-nothing-gets-no-verdict.md`
and ADR 0343.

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
  stream and the compatibility 6, and FFmpeg does not take the stream for the enhancement layer
  of two tracks
- **THEN** the video is read

#### Scenario: A configuration that ends before the compatibility

- **WHEN** the configuration FFmpeg hands on has seven bytes or fewer
- **THEN** opening ends with an error that seizurecheck cannot read the Dolby Vision
  configuration

#### Scenario: A configuration that ends with the compatibility

- **WHEN** the configuration FFmpeg hands on has eight bytes, the last of them the compatibility
  1, and states profile 8 and a base layer in the stream
- **THEN** the video is read

#### Scenario: An enhancement layer track that says it holds a base layer

- **WHEN** `unproven-dolby-vision-enhancement-layer-track-first.mkv` is opened, whose first
  video track states profile 7, an enhancement layer and a base layer in the stream, and whose
  second video track has no configuration
- **THEN** opening ends with an error that it does not read the video, which says that FFmpeg
  takes the stream for the enhancement layer of a Dolby Vision video in two tracks

#### Scenario: An enhancement layer track of a pair that states no base layer

- **WHEN** `unproven-dolby-vision-enhancement-layer-track-first-without-a-base-layer.mkv` is
  opened, whose first video track states profile 7, an enhancement layer and no base layer in
  the stream, and which FFmpeg pairs with the second
- **THEN** opening ends with the error for a stream without a base layer, which names profile 7

#### Scenario: The other track of the same pair

- **WHEN** `dolby-vision-profile-7-base-layer-track-first.mkv`, which holds the same tracks in
  the other order, is decoded
- **THEN** the three frames of its first track are yielded and equal the source

#### Scenario: A configuration that states both layers on the one track of a file

- **WHEN** `dolby-vision-profile-7-in-one-track.mkv` is decoded, whose one video track states
  profile 7, an enhancement layer, a base layer in the stream and the compatibility 6
- **THEN** FFmpeg pairs it with no track, and its three frames are yielded and equal the source
