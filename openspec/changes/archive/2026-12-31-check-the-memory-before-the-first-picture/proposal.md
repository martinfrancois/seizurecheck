# Proposal

## Why

The command compared the memory an analysis needs with the memory there is after the first picture was
decoded. A decoder takes memory for whole pictures, so on a small machine a video with very large pictures could
end the program before the comparison, with no message.

## What Changes

- The first pictures of the video streams are sized with limited decoders before FFmpeg reads ahead to learn about
  the streams.
- A picture above the limit ends the run with exit code 3 and the message about too little memory, before the
  decoder takes memory for it.
- A file with several video streams that can be the video ends the same way when one of them is too large.
- A file with both too large pictures for the memory and another reason for no verdict can end with exit code 3
  where it ended with 2.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: the memory check covers the memory of the decoder.

## Impact

Files whose pictures are far too large for the memory. Every other file keeps its result.
