# Proposal

## Why

FFmpeg drops a picture of an H.264 stream that comes after one shown later, where the stream states too
small a number of such pictures, states none, or starts its order count again. seizurecheck gave a verdict
on the pictures left and did not say so ([issue 919](https://github.com/martinfrancois/seizurecheck/issues/919)).

## What Changes

- An H.264 stream that does not state how far its pictures are out of order has all of them analysed.
- **BREAKING** An H.264 stream of which FFmpeg drops a picture gets no verdict.
- **BREAKING** An H.264 stream whose order count starts again without an IDR picture, where FFmpeg can drop
  pictures or show them in another order, gets no verdict. Near the start of a recording, a report said
  until now that pictures were possibly left out. The same goes for a slice header that seizurecheck cannot read
  far enough to tell.
- **BREAKING** An H.264 stream gets no verdict where a picture comes after 16 or more shown later, or where its
  frame numbers decide the order and skip the 0 they start again from. FFmpeg shows such pictures in another
  order.
- **BREAKING** An H.264 stream gets no verdict where a field with the frame number 0 follows one with another number
  that does not start the order count again, or a field with that other number follows one that does. FFmpeg leaves
  out the frame.
- The analysis version of every rule set goes up.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: every picture of an H.264 stream is yielded in the order it is shown in, or the decoding ends.
- `command-line`: a restart of the order count that FFmpeg misplaces gives no interpretation any more.

## Impact

`crates/seizurecheck-decode`, its fixtures and the documentation. The report formats stay the same. The
decoder can hold more pictures of a stream that does not state how far its pictures are out of order.
