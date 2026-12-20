# Design

## Context

Rule 1 (1) tests the area over the red flash count. Rule 1 (3) asks whether even one red
transition occurred on a pixel in the luminance flash area during the same second.

## Goals / Non-Goals

**Goals**

Give the same verdict and warning for each use of the tier in streaming and batched analysis.
Check the result when only the BT.709 red test counts a transition.

**Non-Goals**

Leave the red flash count, the area limits and the other rule sets unchanged.

## Decisions

Keep the latest red transition date at each pixel. A sampled transition uses its detection
frame and a gradual one uses the first frame of the change. Streaming analysis checks for
overlap once the luminance flash area exceeds a quarter of the frame. Batched analysis checks
for overlap before later frames replace the tile's runs. It applies the result only if the
whole frame's area exceeds the same limit.

Compare two clips with the same gentle flashing and no red transition in the content's
own primaries. Only the clip with a red transition under the BT.709 test fails.

## Risks / Trade-offs

Closing the use of the tier on a red transition would reset the duration. Keep the use open
and withhold its warning even if later frames have no red transition in their window.

The separate dates cost up to four bytes per pixel. Each band allocates them on its first
red transition and shares them between the two luminance readings.
