# Design

## Approach

- `plays::gif` already reads every block of a GIF for the play count and the delays of 0. It now
  notes for each image whether a graphic control extension before it states a delay.
- Where an image has none and FFmpeg's carried delay differs from the 100 ms browsers show, the
  frames get `apng::Timing::Exact` with the delays browsers read, in hundredths of a second.
  `VideoFile::stored_time` checks each frame against the time FFmpeg read, as for an APNG, so a
  frame that FFmpeg split otherwise ends the decoding instead of getting a wrong time.
- Where FFmpeg's parser may split the file into other frames than its images, or reads the
  delay of a short extension, or of one with a second block, from other bytes than browsers do,
  the frames keep FFmpeg's times.

## Why not change FFmpeg's parser

The parser keeps its delay across frames on purpose, and seizurecheck builds FFmpeg without patches.
ADR 0227 has the browser code.
