## Why

[Issue 587](https://github.com/martinfrancois/seizurecheck/issues/587) asked for video at 100,
120,000/1,001 and 120 frames per second to be tested from the file to the verdict. The new decoder
fixtures showed two files that state a rate that is not theirs. H.264 and HEVC at 120,000/1,001 in
Matroska stated 29,011/242, because FFmpeg's Matroska reader reduces the stored nanosecond
duration of a frame to a fraction with no term above 30,000. H.264 at 120,000/1,001 in MXF stated
120, because FFmpeg rounds its guess of the rate to a common rate and its list has no
120,000/1,001. The frames of the Matroska file sat on a grid that drifts from the true one, and
the report named the wrong rate for both.

## What changes

Where FFmpeg's reader states an approximation of the rate the codec states, the decoder takes the
codec's rate: in Matroska when the nanosecond duration of one frame at the codec's rate reduces to
the stated rate, and in MXF when the codec's rate is the edit rate. The same holds at
60,000/1,001 in Matroska. A codec that states no rate, such as ProRes, keeps FFmpeg's rate.

Video at 100, 120,000/1,001 and 120 frames per second is tested from the file to the verdict in
H.264 and HEVC in MP4 and Matroska, ProRes in MOV and H.264 in MXF.

## Capabilities

### Modified Capabilities

- `decoding` takes the codec's rate where FFmpeg's Matroska or MXF reader states an approximation
  of it, and gives each frame above 60 frames per second its exact time.
- `report` states the rate of the grid of the frame slots, which is the codec's rate for such a
  track.

## Impact

H.264 and HEVC in Matroska at 60,000/1,001 and 120,000/1,001, and H.264 in MXF at 120,000/1,001,
state their true rate and have exact frame times. A frame time moves by nanoseconds per frame, so a
verdict can move only where a window ends that close to a frame. The analysis versions of 0.4.0 are
already one above `main`.
