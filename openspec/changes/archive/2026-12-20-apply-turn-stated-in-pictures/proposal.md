# Proposal

## Why

[Issue 609](https://github.com/martinfrancois/seizurecheck/issues/609) shows that an H.264 or
HEVC stream can state its turn in a display orientation message instead of the container's
display matrix. FFmpeg gives the decoded picture that turn and the `ffmpeg` program shows it
turned, but seizurecheck read only the container's matrix. A picture stored on its side was
therefore analysed as stored: WCAG and Trace measured their window and the pattern rules their
band in the wrong shape, without a word in the report.

## What Changes

- **BREAKING** Turn and mirror every frame as the display matrix FFmpeg gives the decoded
  pictures asks, which includes a turn an H.264 or HEVC stream states in a display orientation
  message. The verdicts of such files change, and every rule set's analysis version rises.
- **BREAKING** Refuse a video whose container and pictures ask for different turns, or whose
  pictures ask for a turn that differs from the one of earlier pictures, with a message that names
  both turns. Such a file now exits with code 2.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding` reports and applies the turn of the decoded pictures, and refuses two turns.
- `command-line` judges a picture whose stream states the turn as the same picture stored upright.

## Impact

`seizurecheck-decode` reads the display matrices of each decoded frame. The CLI's description of
a turn moves into `Orientation::in_words`. Reports of files whose pictures state a turn change, and
the analysis version of every rule set rises by one.
