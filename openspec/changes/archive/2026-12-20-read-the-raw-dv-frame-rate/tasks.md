## 1. Find the cause

- [x] 1.1 Reproduce the refusal of raw DV PAL and NTSC files and read the rates FFmpeg states.

## 2. Test first

- [x] 2.1 Add a raw DV NTSC fixture to `generate.sh` and its digest.
- [x] 2.2 Test the frame rate of both raw DV files in the decoder and their memory estimate
  through the command, and watch both fail.

## 3. Take the rate of the DV system

- [x] 3.1 Take `r_frame_rate` as the rate of a raw DV file and record the choice in ADR 0439.
- [x] 3.2 Run the decoder and command tests, Clippy, the formatting check and the specification
  check.
