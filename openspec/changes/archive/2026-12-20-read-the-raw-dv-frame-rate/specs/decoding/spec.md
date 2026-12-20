## ADDED Requirements

### Requirement: The frame rate of a raw DV file

The decoder SHALL report the frame rate of a raw DV file as FFmpeg's `r_frame_rate` for the
stream, in place of the average rate FFmpeg's raw DV reader states, which is one over the stream's
time base of 1/60,000 s. Why:
`docs/adr/0439-a-raw-dv-file-has-the-frame-rate-ffmpeg-finds-on-its-frames.md`.

#### Scenario: DV25 PAL in a raw DV file and in AVI

- **WHEN** a raw DV file and an AVI file that each hold DV25 PAL at 720 by 576 pixels are opened
- **THEN** each has the frame rate 25

#### Scenario: DV25 NTSC in a raw DV file

- **WHEN** a raw DV file that holds DV25 NTSC at 720 by 480 pixels in 4:1:1 is opened
- **THEN** its frame rate is 30,000/1,001

## MODIFIED Requirements

### Requirement: DV in raw DV, MOV and AVI

The decoder SHALL read DV25 in 4:2:0 from a raw DV file, from MOV and from AVI, DV25 NTSC in 4:1:1
from a raw DV file, and DVCPRO50 in 4:2:2 and DVCPRO HD at 1280 by 1080 in 4:2:2 from MOV and from
AVI.

#### Scenario: The DV formats in each container

- **WHEN** a frame of DV25 PAL is decoded from a raw DV, a MOV or an AVI file, or a frame of
  DVCPRO50 or of DVCPRO HD 1080 from a MOV or an AVI file
- **THEN** the file reports its container, the codec `dvvideo`, its pixel format and its size, and
  yields its frame

#### Scenario: DV25 NTSC in a raw DV file

- **WHEN** a frame of DV25 NTSC is decoded from a raw DV file
- **THEN** the file reports the container `dv`, the codec `dvvideo`, the pixel format `yuv411p`
  and the size of 720 by 480 pixels, and yields its frame
