## 1. Tests

- [x] 1.1 Pin the frame count, rate, scan, codec, container and stream of an interlaced MXF file in
  the JSON, the HTML report and the summary.
- [x] 1.2 Pin a null rate for frames off the grid, an exact fractional rate, the stated rate of an
  MPEG-1 elementary stream and the rate of a file that lost a frame.
- [x] 1.3 Pin the grid test in the decoder.

## 2. Implementation

- [x] 2.1 Keep the grid of the stated rate in the decoder and note the rate the frames hold.
- [x] 2.2 Add the fields to the report model, the HTML report and the summary.
- [x] 2.3 Regenerate the schema and the example reports, and raise `schema_version` to 1.1.

## 3. Docs

- [x] 3.1 Record ADR 0430 and narrow ADR 0362.
- [x] 3.2 Point the docs that ask for the frame count at `video.frames`, and update the summary
  examples and the README demo.
