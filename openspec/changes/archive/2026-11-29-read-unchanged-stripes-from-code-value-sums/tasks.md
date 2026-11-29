## 1. Reproduce

- [x] Regenerate the five stationary encodes and the encodes that move by an eighth of a pixel from the commands in issue 205, and record the verdicts of the base.
- [x] Draw stripes whose edge samples cross the middle every 15 frames, the same stripes moved by an eighth of a pixel, and stripes that ripple for a frame. The two that stay fail on the base.

## 2. Measure and decide

- [x] Compare luminance, its square root and grey code values, and surroundings of 1 to 15 tiles across, on the decoded encodes.
- [x] Record the decision and the numbers in ADR 0292.

## 3. Implement

- [x] Add the stage with unit tests at its limits, and read its two flags in the tile classes.
- [x] Raise the analysis versions of the four rule sets with a pattern rule and pin the digests.
- [x] Run the pattern tests, the 13 encoded controls and the measurement of time and memory.
- [x] Draw lines and bands of 8 rows that go a pixel opposite ways, which cancel in the sum of a tile, and read the window of each edge against a reference frame.
- [x] Update the pattern model, its known limits and the list of what a pass does not cover.
