# Design

## Approach

- `stated_rates::StatedRates` holds whether a header of a stream stated no frame rate, and gives
  the error `Unstated`, whose message ends in the advice of `DecodeError::NoFrameRate`.
- The readers of the colours read on to the timing fields: `h264::FrameNumbers` takes every
  sequence parameter set, `hevc::ColourDescriptions` the sets a slice of the base layer reaches,
  with the video parameter set's timing information first, and `av1::ColourDescriptions` every
  sequence header.
- `Source` checks the rates after each packet only for FFmpeg's readers `h264`, `hevc` and `obu`,
  and refuses the stream as one it does not read.
- `obu` joins `TIMED_BY_THE_FRAME_RATE`, so `stream_facts` takes FFmpeg's codec rate for it and
  `clock_of` refuses it without one.

## Why not only at opening

FFmpeg reads only the first frames while it opens a file, so a header further on is not seen
there.
