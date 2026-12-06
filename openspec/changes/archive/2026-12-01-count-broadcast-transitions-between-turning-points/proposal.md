# Proposal

## Why

ITU-R BT.1702-3, Ofcom Annex 1, ISO 9241-391 and the NHK/JBA guideline borrowed the 66 ms of the Trace Center 2024 proposal for a transition, a time none of their texts states. Slow flickers pass them because of it. A triangle wave of 3.75 flashes a second between black and 31 cd/m2 passes all four at every frame rate, because each change takes 133 ms, and so do the rises over three frames at 30 fps of the 2024 paper and gradual red flashes on a curved path (issue 181).

## What Changes

- The four rule sets also count luminance transitions between turning points, as WCAG does under ADR 0235: a change counts once it reaches the critical difference from the pixel's last turning point, however long it takes. They keep the count within 66 ms next to it, and a frame fails a limit when either count breaks it, so nothing that failed before passes. Each count goes through the rule set's limits, relaxed tier and warnings, and the result joins their failures, warnings and counts.
- The four count red transitions in the three ways WCAG does (ADRs 0280 and 0291), with the two gradual counts read per pixel, where WCAG reads coarse blocks.
- NHK/JBA rule 2 keeps the 66 ms for scene changes, from a detection stage of its own.
- The Trace Center 2024 proposal keeps its 66 ms.
- A time range under the four is analysed from the start of the file.
- The analysis versions rise: ITU-R, Ofcom and ISO from 35 to 36, NHK/JBA from 34 to 35.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: the 66 ms apply to the Trace Center 2024 proposal and NHK/JBA scene changes; the four broadcast rule sets also count transitions between turning points, and either count can fail a frame; the stages they share.

## Impact

Flash and red-flash analysis in `seizurecheck-core` (`rule_set.rs` and the four rule set files, `analysis/setup.rs`, `analysis/red_cohorts.rs`, `analysis/rule_state.rs`, `analysis/finish.rs`, `analysis/join.rs`), three new interpretations in place of `transition-within-66-ms` for the four, the real-footage recordings and report digests of the four, and the pages that describe the transition reading.
