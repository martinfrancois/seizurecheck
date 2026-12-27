# Proposal

## Why

The pictures for the HTML report wait on the disk while the video is read, but they counted against the
memory set aside for them. In a long video with many failures the oldest were dropped and decoded again
later, though the disk had room.

## What Changes

- Pictures count against that memory only while they take memory.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: the limit on kept pictures holds while they wait in memory.

## Impact

`stills.rs` and `waiting.rs` of `crates/seizurecheck-cli`. No report changes.
