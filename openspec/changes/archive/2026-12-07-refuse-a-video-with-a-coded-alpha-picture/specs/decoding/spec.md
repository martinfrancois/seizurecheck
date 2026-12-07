## ADDED Requirements

### Requirement: Transparency stored as a second coded picture

Decoding SHALL end with an error that seizurecheck does not read the video, whose reason names
the transparency, at the first packet of a VP8 or VP9 stream that FFmpeg hands on with Matroska
block addition 1, which holds the opacity of the frame as a second coded picture. Neither a
track that says `AlphaMode` 1 nor a block addition with another number SHALL end the decoding
by itself. Why:
`docs/adr/0331-a-video-whose-transparency-is-a-second-coded-picture-is-not-read.md`.

#### Scenario: A VP9 or VP8 video with an alpha picture beside each frame

- **WHEN** `vp9-alpha.webm` or `vp8-alpha.webm` is opened: three frames coded by libvpx from a
  source with opacity, whose track says `AlphaMode` 1 and whose blocks each carry a block
  addition with the number 1
- **THEN** opening fails with an error that seizurecheck does not read the video, whose reason
  names the transparency, at the first packet and before any frame

#### Scenario: The block additions without the statement of the track

- **WHEN** `vp9-alpha-not-stated.webm`, the packets of `vp9-alpha.webm` under a track that does
  not say `AlphaMode`, is opened
- **THEN** opening fails with the same error

#### Scenario: The first alpha picture beside a later frame

- **WHEN** `vp9-alpha-after-opaque-frames.mkv` is decoded: three opaque frames and then the
  three frames of `vp9-alpha.webm`, joined in a Matroska file that is no WebM
- **THEN** the first three frames are yielded, and decoding ends with the same error at the
  packet of the fourth frame

#### Scenario: The statement of the track without a block addition

- **WHEN** `vp9-alpha-stated-without-alpha.webm`, opaque pictures under a track that says
  `AlphaMode` 1 with no block addition, is decoded
- **THEN** its three frames are yielded, and no frame counts as transparent

#### Scenario: A block addition with another number

- **WHEN** `vp9-block-addition-2.webm`, `vp9-alpha.webm` with the number 2 in each block
  addition, is decoded
- **THEN** its three frames are yielded, and no frame counts as transparent

#### Scenario: An opaque VP9 video

- **WHEN** `vp9-420-8.webm`, a VP9 video in WebM without block additions, is decoded
- **THEN** its three frames are yielded
