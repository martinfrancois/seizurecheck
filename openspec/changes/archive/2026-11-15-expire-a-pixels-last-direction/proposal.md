# Proposal

## Why

The analysis keeps the direction of each pixel's last transition without a time limit, so a rise
at 9 s does not count on a pixel that rose at 1 s and held its level
([issue 66](https://github.com/martinfrancois/seizurecheck/issues/66)). No text asks for that, a
count then depends on every frame before it, and a check of a time range can't give the whole
file's count: 16 of 23 time ranges of the real footage reported more than the whole file.

## What Changes

- A transition continues the run before it only when the pixel's last transition has the same
  direction and is less than one second old, the counting window. After a pause of a second or
  more it starts a run. This holds for luminance and red transitions under every rule set, for
  the relaxed tier of NHK/JBA and for its scene changes.
- Every rule set's analysis version goes up: ITU-R BT.1702-3, Ofcom and ISO 9241-391 to 5, WCAG
  2.3.1, the Trace Center proposal and NHK/JBA to 3. No verdict on Trace's media, the rebuilds of
  documented broadcasts or the real footage changes. Areas on real footage grow a little.
- The margin before a time range grows by one counting window, to 2.066 s for WCAG, 2.101 s for
  the Trace proposal, 5.066 s for NHK/JBA, 7.066 s for ITU-R and Ofcom, and 7.066 s plus 1/65 s
  for ISO 9241-391 and for all six together. A range then reports the flash failures the whole
  file has on its frames.
- Each counting stage holds 3 bytes per pixel more.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: a run ends when the pixel's last transition has left the counting window,
  and a time range reads one counting window more before the span of the extended-flashing
  warning.
- `command-line`: the margin before a time range, and what a range reports of the whole file's
  flash failures.
- `itu-r-bt1702`, `ofcom-annex-1`, `iso-9241-391`: analysis version 5.
- `wcag-2-3-1`, `trace-2024-proposal`: analysis version 3.
- `nhk-jba-guideline`: analysis version 3, and a run of scene changes ends the same way.

## Impact

- `crates/seizurecheck-core`: the counter in `flash/counting.rs` keeps the frame of each pixel's
  last transition, `time_range.rs` adds a counting window to the margin before, and the rule
  sets carry their new analysis versions.
- `crates/seizurecheck-cli` and `crates/seizurecheck-report`: the help of `--from` and `--to` and one
  comment of the report model, with the schema generated from it. No field changes.
- `docs/reference-set/real-footage-results.toml`: every result recorded again.
- `docs/adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md`, which replaces
  ADR 0044 and ADR 0153, and the pages that describe counting and time ranges.
