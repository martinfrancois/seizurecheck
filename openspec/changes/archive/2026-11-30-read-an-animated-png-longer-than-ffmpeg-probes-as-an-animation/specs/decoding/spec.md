## ADDED Requirements

### Requirement: An animated PNG longer than FFmpeg's probe before its first frame

The decoder SHALL read a PNG file as an animation, with FFmpeg's APNG reader, where its chunks up
to the first `IDAT` chunk pass the test of FFmpeg's APNG probe read over the whole file, also
where they do not fit the bytes FFmpeg probes first. Why:
`docs/adr/0313-an-animated-png-longer-than-ffmpeg-s-probe-before-its-first-frame-is-read-as-an-animation.md`.

#### Scenario: A text chunk longer than FFmpeg's probe

- **WHEN** `apng-with-a-text-chunk-longer-than-ffmpeg-probes.apng`, `apng-rgba-8.apng` with a text
  chunk of 4,096 bytes after `IHDR`, is decoded
- **THEN** it is read with the `apng` reader, states that it plays for ever, and yields the 3
  frames of `apng-rgba-8.apng` at their times

#### Scenario: The same file written twice

- **WHEN** `apng-with-a-text-chunk-longer-than-ffmpeg-probes-written-twice.apng` is decoded
- **THEN** it yields the 3 frames of the first copy, as `apng-rgba-8.apng` gives them
