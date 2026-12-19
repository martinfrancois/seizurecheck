# Proposal

## Why

A clip cut with stream copy can have repeated frame times. When seizurecheck cannot place
a frame, the message identifies the frame but gives no way to check that part of the film.

## What Changes

- Explain that a cut made with stream copy is a common cause of these timing problems.
- Suggest checking the original file with `--from` and `--to` or cutting it again with
  re-encoding.
- Give the same advice for frames out of order at the start or end of an edit.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding` adds advice to two errors about frame times.

## Impact

The decoder's messages, standard error and the guide to the output change. The decoder
places the same frames as before and the command still gives no verdict in both cases.
