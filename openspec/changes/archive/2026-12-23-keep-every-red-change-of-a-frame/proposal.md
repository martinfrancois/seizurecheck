# Proposal

## Why

In [issue 884](https://github.com/martinfrancois/seizurecheck/issues/884), the check that skips the
count of gradual red changes where it cannot matter loses pixels that changed. It happens in 8-bit
YCbCr pictures whose width is a multiple of 64 pixels, when areas with different colours between
low and red lie close together. A video that ends during the flashing can then pass on several
threads and fail on one.

## What Changes

Keep every pixel that changes against an earlier frame, also when enough pixels were already found
for that frame.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis` names this case where it promises the same results on any number of threads.

## Impact

Under Ofcom Annex 1 and ISO 9241-391 a video that passed on several threads can now fail. The
result on one thread stays the same, and so does the report format.
