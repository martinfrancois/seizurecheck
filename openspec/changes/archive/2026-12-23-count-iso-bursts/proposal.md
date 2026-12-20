# Count short bursts under ISO 9241-391

## Why

Merging nearby transitions can turn ten flashes in a second into two. Issue #429 gives a
144 fps example. Removing the upper bound would let two patches that start a second apart
fail together even when neither covers enough of the picture.

## What Changes

Under ISO, test the count in the second and the merged count separately. Use the larger
area and measure balance in that area. Apply the two counts to red and luminance flashes.
Keep the Trace proposal's procedure.

The count of a flash that moves (ADR 0465) keeps merging fast flashes. A short fast burst on an
object that leaves each pixel before its seventh change passes with the warning of a possible flash
on a moving object, and the page of what a pass does not cover says so.
