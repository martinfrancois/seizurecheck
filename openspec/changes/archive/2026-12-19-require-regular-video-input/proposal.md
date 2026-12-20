# Proposal

## Why

Taking the fingerprint consumes a pipe. When seizurecheck opens the same path to decode the
video, it finds no bytes and blames the file. Opening a named pipe also waits for a writer.

## What Changes

Refuse a pipe or device before opening it and tell the user to save the video to a file.
Keep checking a regular file reached through a link, including a file redirected to
`/dev/stdin` on Linux.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line` requires a regular file for the video.

## Impact

The change affects the command, its tests and the guide to reading the output. The decoder
and the rules that decide a verdict stay the same.
