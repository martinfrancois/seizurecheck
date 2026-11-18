# Whole-video transition counts

## Why

Issue #33 asks for counts below the failure limit. A passing video currently has an empty
chart even when its transition count reaches the limit.

## What changes

Record nonzero counts on every reported frame. Flash counts require the same area or viewing
window as the judging pipeline. Record admitted scene-change runs separately. Retain bounded
history and disclose saturated counts as lower bounds. Map the timeline to `WholeVideo` and
add `lower_bound` to count stretches in JSON schema 2.8 and HTML.

## Capabilities

### Modified capabilities

- `report`: whole-video count timelines with area qualification and saturation disclosure.

## Impact

Core analysis/counting, CLI mapping, JSON/HTML reports and their tests. No verdict rule,
analysis version, media fixture or recorded reference outcome changes.
