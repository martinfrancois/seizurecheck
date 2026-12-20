# Tasks

## 1. Test and implement

- [x] 1.1 Write CLI tests with FFV1 files in NUT of HDV stripes of 4:3 pixels, coarse stripes of
  10:11 pixels under a stated screen, and a shape of 5:1, an APNG whose pHYs chunk states pixels
  that are not square, and an interlaced file of wide pixels, and see them fail.
- [x] 1.2 Read the pixel shape with `av_guess_sample_aspect_ratio`.
- [x] 1.3 Repeat whole columns or rows before the turn in `PresentedVideo`, and size the memory
  estimate by the frames as shown.
- [x] 1.4 Replace the interpretation and refuse a shape further than 4 times from square.
- [x] 1.5 Record the decision, narrow the limit and raise the analysis versions.

## 2. Verify

- [x] 2.1 Run the decode, CLI and report tests and the real-footage comparison.
- [x] 2.2 Validate and archive the change.
