## Approach

`Region::Window` gains `also_stated`, the other fields of the rule set on a stated screen. Under a
stated viewing condition `add_rule_set` adds, for each of them, a state for every reading the rule
set already has, measured in that field's window and joined to the state before it as a second
reading of luminance transitions is (ADR 0325). Each such state has its own counting stage where
its admission depends on the window, as the Trace proposal's synchrony gate does, its own red
cohorts and its own small-burst check. It reads no scene changes and no patterns, and gives no
warning of extended flashing.

`Failure::extend_by` keeps the larger flash area of two windows of different sizes as the larger
share of its window, with that window's pixels. The result lists the other windows, and the
command maps a failure's area onto the window whose pixels its region holds. The fused batch path
declines a run with other windows, so a stated run with them goes through the general path.

## Risks

A stated WCAG run measures two windows and a stated Trace run three, so their window searches run
two and three times. The default viewing condition, where the real-footage verdicts are recorded,
keeps one window a rule set.
