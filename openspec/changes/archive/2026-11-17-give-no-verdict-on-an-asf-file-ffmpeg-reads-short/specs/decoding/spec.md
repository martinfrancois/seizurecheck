## ADDED Requirements

### Requirement: An ASF file whose data packets hold more frames than FFmpeg reads

The decoder SHALL end with an error that seizurecheck does not read the file where the whole data
packets of an ASF file hold more media objects of the video stream from their start to their end
than FFmpeg hands on packets of it, once FFmpeg has read the last packet, unless the video is
H.264, HEVC, MPEG-4 Part 2 or MPEG-2 video. Why:
`docs/adr/0230-an-asf-file-whose-packets-hold-more-frames-than-ffmpeg-reads-gets-no-verdict.md`.

#### Scenario: A file of `asfmux` of which FFmpeg reads 2 of 3 frames

- **WHEN** an ASF file whose one data packet holds 3 frames, with a packet length that leaves
  out its padding, is decoded
- **THEN** 2 frames are yielded and decoding ends with an error that seizurecheck does not read the
  file, which names 3 frames and 2

#### Scenario: An ASF file FFmpeg reads whole

- **WHEN** an ASF file whose frames FFmpeg all reads is decoded, or one written to a pipe and cut
  at a packet boundary
- **THEN** every frame is yielded and no error
