# Proposal

## Why

An H.264 recording can start at a picture that marks every earlier picture as unused for reference. The
order count starts again there. seizurecheck compared the pictures after it with the count from before,
and every verdict said that pictures of the video were left out although all were analysed
([issue 900](https://github.com/martinfrancois/seizurecheck/issues/900)).

## What Changes

- Pictures after such a picture are no longer said to be left out.
- Where seizurecheck cannot read whether a picture does so, it no longer states a number.
- The same holds where FFmpeg can leave a picture out because it expects the old count: the picture that
  starts the count again, if it states a lower count than one before it, and the pictures up to the next
  reference picture, if FFmpeg counts them in another order.
- The report then names both reasons for which FFmpeg leaves pictures out near the start of a video.
- Pictures missing at the end of a stream are also found where the count started again near its start.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: which pictures of a recording that starts inside a stream are listed as left out.

## Impact

`crates/seizurecheck-decode`, its fixtures, the texts on a start that was possibly left out, and ADR 0443. The
report formats and the verdicts stay the same.
