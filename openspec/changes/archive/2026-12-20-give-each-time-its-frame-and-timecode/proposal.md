## Why

A broadcast QC operator finds a failure in an edit by its timecode and compares the frames it
spans with a certificate from another analyser. The report gives every time only as seconds from
the first frame and ignores the start timecode the file states, so each failure needs a
conversion by hand, and `--from` and `--to` refuse the timecode a failure list gives. See
[issue 408](https://github.com/martinfrancois/seizurecheck/issues/408).

## What changes

- Each time in the JSON report gains `frame`, its frame number on the grid of the frame rate,
  and `timecode`, the label the file's start timecode counts to at that frame. `video` gains
  `timecode`: the start timecode, where the file states it, the frames per second it counts and
  whether it is drop frame.
- The HTML report writes each failure's and warning's span and each still's time as
  "10:00:03:19 (0:03.76, frame 94)", and a failure's heading gives the frames it spans.
- The summary gives the timecodes and frames under each failure and warning, and the start
  timecode on its "Video" line.
- `--from` and `--to` take a timecode, `hh:mm:ss:ff` or `hh:mm:ss;ff`, and a frame number such as
  `94f`.
- **BREAKING** for programs that use the Rust library: `seizurecheck_report::Time` and `Video`
  and `seizurecheck_decode::VideoInfo` gain fields.

## Capabilities

### New capabilities

None.

### Modified capabilities

- `report`: the frame number and the timecode of a time, the start timecode, and how the HTML
  report writes a time.
- `command-line`: times of a time range, the Video line, and the frames of each finding in the
  summary.

## Impact

The decoder reads the start timecode from FFmpeg's tags. The command, both reports, the schema,
the example reports, the docs and the README demo text change. No verdict changes.
