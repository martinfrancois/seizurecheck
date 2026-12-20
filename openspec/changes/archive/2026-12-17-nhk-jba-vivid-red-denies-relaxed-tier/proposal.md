## Why

Rule 1 (3) of the NHK/JBA guideline grants the relaxed tier only after rule 1 (1) on vivid red is
met. Previously, gentle luminance flashing over more than 25% of the frame that included vivid red
on a subset of those pixels passed through the relaxed tier with only a warning when the vivid red
portion did not separately breach rule 1 (1).

## What Changes

Check exact per-pixel overlap between the NHK/JBA luminance flash area and NHK/JBA vivid red
transitions within the current one-second counting window on both the streaming and all-six
batched analysis paths. When overlap is found, refuse the relaxed tier on that frame with a
luminance `Limit::Flashes` failure citing `rule 1 (3)` without resetting ongoing relaxed-tier
state, allow that failure in the CLI report mapping, and raise `NHK_JBA_2020.analysis_version`
to 2.

## Capabilities

### Modified Capabilities

- `nhk-jba-guideline`

## Impact

Affects `seizurecheck-core` (`flash::counting`, `flash::counting_bs`, `analysis::tier`,
`analysis::rule_state`, `analysis::counting`, `analysis::batch_all6`, `rule_set::nhk_jba`) and
`seizurecheck-cli` (`mapping`).
