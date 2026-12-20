## Why

The command refused every raw DV file before the analysis, with a memory estimate of about 100 GB
for pictures of 720 by 576 pixels
([issue 787](https://github.com/martinfrancois/seizurecheck/issues/787)). The same pictures in AVI
or MOV got a verdict. FFmpeg's raw DV reader states an average rate of 60,000 frames per second,
one over the stream's time base, and the estimate adds 4 bytes per pixel for each frame per second
above 60.

## What changes

The decoder reports the frame rate of a raw DV file as FFmpeg's `r_frame_rate`, the rate its
frames are spaced at: 25 frames per second for the 625-line system and 30,000/1,001 for the
525-line one. The memory estimate, the expected frame count of a time range and the clock's frame
duration take that rate.

## Capabilities

### Modified Capabilities

- `decoding` reports the frame rate of a raw DV file as the rate of its DV system.
- `command-line` estimates the memory of a raw DV file as it does for the same pictures in AVI.

## Impact

A raw DV file gets a verdict without `--memory-mb`. The frames and their times stay the same, so a
raw DV file that got a verdict with a large `--memory-mb` keeps it.
