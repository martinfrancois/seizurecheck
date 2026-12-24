# Proposal

## Why

[Issue 925](https://github.com/martinfrancois/seizurecheck/issues/925): on some videos the check
stopped with an internal error, "histogram count stays non-negative". Two rule sets with nearly the
same detectors share the runs they count. When the first change of the video, or the frame with
the first colour, was a change for one of them only, the other took over its runs. Frame by frame,
and in batches at a width that isn't a multiple of 64, the check then stopped. In batches at other
widths it went on, and a result could differ from that of the rule set alone.

The same runs could also go wrong without an error when a second holds fewer than nine frames, as at
7 frames per second or after a slowdown. Ofcom and ISO 9241-391 could then pass a video with ITU-R
beside them that each fails alone.

In batches at a width that isn't a multiple of 64, the balanced transitions of a failure were read
from an out-of-date copy of the shared runs. That changed their count and the interpretation that
rests on it, and no verdict.

## What Changes

- A rule set never takes over a run that only another rule set counted.
- The balanced transitions of a failure are counted from the runs that are shared.
- A video that stopped the check for this reason gets its verdicts.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: the requirement on the same result alone and together gains a scenario for a
  first change that only one rule set counts, and one for fewer than nine frames in a second. It also
  gains one for the balanced transitions of a failure.

## Impact

`analysis::counting`, `flash::counting` and `flash::balance` in `crates/seizurecheck-core`. It can change a result of Ofcom and of ISO
9241-391 where they were checked together with ITU-R BT.1702-3. The analysis versions of these rule
sets cover this change, because no release has them yet.
