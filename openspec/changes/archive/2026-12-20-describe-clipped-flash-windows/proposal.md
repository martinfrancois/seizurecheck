# Proposal

## Why

A window can extend beyond the frame. The summary and HTML give the share of the
whole window but name only the dimensions inside the frame. That can make a flash
covering every visible pixel appear to cover only part of the visible picture.

## What Changes

- Name the full window and its pixel count beside the share when a window extends
  beyond the picture. Keep the visible dimensions and position in the HTML details.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `report` distinguishes the area used for the percentage from the visible rectangle.

## Impact

The summary and HTML wording change. The JSON, verdict and area limit stay the same.
