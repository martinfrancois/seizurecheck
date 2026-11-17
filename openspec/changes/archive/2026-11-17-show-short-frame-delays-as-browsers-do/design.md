# Design

## Approach

- `shown_delays::ShownDelays` sits between the stored time of a frame and the clock. It scales
  the stored time into a time base that holds 100 ms as a whole number of ticks, lengthens a
  short delay to 100 ms, and moves every later frame of the pass by what the frames before it
  gained. `VideoFile::repeat` starts it again for each pass.
- The clock reads the time base of `ShownDelays`, so every frame of an animated image is in it,
  also when no delay is short.
- FFmpeg's APNG reader gets `default_fps` 10 so that a zero delay lasts 100 ms, and the WebP
  reader `min_delay` 0 so that `ShownDelays` sees and counts the short delays it would lengthen
  on its own.
- The bound on passes is checked once, when the first pass ends and the loop gets its length.

## Why not a bound alone

A bound alone would refuse an AVIF or APNG file that every browser shows as an ordinary
animation, and would keep analysing a GIF of 10 ms frames ten times as fast as browsers show it.
ADR 0224 has the browser code and the other options.
