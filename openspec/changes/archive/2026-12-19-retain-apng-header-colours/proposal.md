## Why

A viewer uses one colour description for a whole animated PNG. With a gamma of 45,455
and a higher priority colour chunk, FFmpeg switches to gamma 2.2 on the second frame.
The command then refuses the animation even though its colours never changed.
When an ICC profile supplies those colours, the report also says the picture
has no colour tags. That hides a different set of primaries or a different curve.

## What changes

Read the first picture's colour description across the animation. Keep checking
independent pictures in a stream of PNG files. Recognise two specific ICC profiles
for sRGB and Display P3. Refuse an unrecognised profile when it determines the
colours of a still or animated PNG.

## Capabilities

### Modified capabilities

- `decoding` covers colour tags in still and animated PNGs.

## Impact

The command gives a verdict on the affected animations. An unsupported ICC profile gets no verdict.
A real change of colour tags in another video still ends the check.
The P3 primaries change the luminance of some colours enough to change the verdict
of each rule set. Raise all six analysis versions under ADR 0032.
