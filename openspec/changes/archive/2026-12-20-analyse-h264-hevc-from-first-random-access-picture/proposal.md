## Why

A capture of an H.264 or HEVC broadcast starts inside a stream. FFmpeg logs errors for the
pictures before the first one decoding can start at, and seizurecheck refused every such file.
See [issue 407](https://github.com/martinfrancois/seizurecheck/issues/407).

## What changes

Leave out the packets before the first random access picture of an H.264 or HEVC stream that
starts inside a longer one, and analyse the pictures from it on. Forgive the errors about missing
parameter sets that FFmpeg's read-ahead decoders and parser log at the opening of such a file, and
three H.264 messages about reference pictures from before the start. List the packets and the
leading pictures left out as interpretations, and say under the first line of the summary, in the
HTML report and in the JSON report how long the start that was left out is. Refuse a stream with no
such picture, and one in a track whose edit list shows media from before it.

## Capabilities

### New capabilities

None.

### Modified capabilities

- `decoding` starts an H.264 or HEVC stream that starts inside a longer one at its first random
  access picture.
- `command-line` lists what was left out at the start and says so under the first line.
- `report` names the start that was left out and its length, and counts the container's timecode on
  to the first frame analysed.

## Impact

The decoder, its fixtures and the command line gain tests. Files that were refused before get a
verdict. An H.264 stream that starts at an I picture without a recovery point message, or with one
that lacks the exact match flag, had a verdict where FFmpeg logged no error. It is now refused, or
analysed from a later start. The analysis versions stay: `main` already raised all six since the last release. The
schema stays 2.1, which `main` raised since the last release, with one added field.
