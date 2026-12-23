# Proposal

## Why

In [issue 870](https://github.com/martinfrancois/seizurecheck/issues/870), two areas flash red in
step, but one of them reaches its extreme colour a few frames after the other. Each area is under
the area limit alone. On several threads the check that skips the count of gradual red changes
where it cannot matter misses these changes. The report then differs from the one of a single
thread, and a video that ends during the flashing can pass on several threads and fail on one.

## What Changes

Date a held colour by the last frame that shows it, as the count itself does.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis` names this case where it promises the same results on any number of threads.

## Impact

Under Ofcom Annex 1 and ISO 9241-391 a video that passed on several threads can now fail. The
result on one thread stays the same, and so does the report format.
