## ADDED Requirements

### Requirement: A GIF image without a graphic control extension lasts 100 ms

The decoder SHALL give a GIF image without a graphic control extension before it the delay of 0
that browsers read, which lasts 100 ms, and SHALL count it with the lengthened delays, where
FFmpeg splits the file into one frame per image. Why:
`docs/adr/0227-a-gif-frame-without-a-graphic-control-extension-lasts-100-ms.md`.

#### Scenario: The second of three frames of 500 ms has no extension

- **WHEN** a GIF of three frames that state 500 ms, without the extension before the second
  image, is decoded
- **THEN** its frames start at 0, 500 and 600 ms, the second pass at 1,100 ms, and 1 lengthened
  delay is counted

#### Scenario: A GIF that FFmpeg may split otherwise keeps FFmpeg's times

- **WHEN** a GIF has an image without an extension, and also one of these: a graphic control
  extension shorter than 4 bytes or with a second block, a second image before its first
  extension, a byte that is no block, or bytes after its trailer
- **THEN** its frames keep the times FFmpeg reads

### Requirement: A longer GIF graphic control extension states its delay in its first 4 bytes

The decoder SHALL read the delay of a GIF graphic control extension longer than 4 bytes from its
first 4, as Firefox and FFmpeg read it. Why:
`docs/adr/0227-a-gif-frame-without-a-graphic-control-extension-lasts-100-ms.md`.

#### Scenario: An extension of 6 bytes that states a delay of 0

- **WHEN** a GIF image follows a graphic control extension of 6 bytes whose delay is 0
- **THEN** the image counts as a delay of 0
