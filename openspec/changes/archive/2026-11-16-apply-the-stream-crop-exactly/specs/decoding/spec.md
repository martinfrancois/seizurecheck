## ADDED Requirements

### Requirement: The crop a stream states

The decoder SHALL yield the picture the crop a video stream states defines, at the exact column
and row on every edge. Why: `docs/adr/0212-the-crop-a-stream-states-is-applied-exactly.md`.

#### Scenario: A left crop of 2 columns

- **WHEN** an H.264 stream of 64 by 32 coded samples whose sequence parameter set crops 2 columns
  off the left, 2 rows off the top and 4 off the right and the bottom is decoded
- **THEN** each frame is 58 by 26 pixels, and its first column is column 2 of the coded picture
