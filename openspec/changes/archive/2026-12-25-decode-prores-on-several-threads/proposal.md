# Proposal

## Why

[Issue 694](https://github.com/martinfrancois/seizurecheck/issues/694): the check of an hour of ProRes
in high definition should take well under half an hour. One decoder thread gives about 53 pictures a
second, so the analysis waits for it.

## What Changes

- The command decodes ProRes on several threads, as it does H.264, HEVC, VP9 and AV1, and starts again
  on one thread after any error.
- It does so only when the pictures of these threads fit beside the estimate for video that flashes over
  the whole frame. No file is refused or warned about because of them.
- No verdict, report or message changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: ProRes joins the codecs that may decode on several threads.
- `command-line`: a new requirement says when the command decodes ProRes on one thread.

## Impact

The decoder's list of codecs, and the memory that the command counts before the analysis starts.
