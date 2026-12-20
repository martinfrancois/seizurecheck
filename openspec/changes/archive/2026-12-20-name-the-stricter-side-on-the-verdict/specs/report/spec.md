## ADDED Requirements

### Requirement: A fail names the stricter side every failure rests on

When every failure of a rule set rests on an interpretation whose applied reading is the stricter
side of a point the text is silent on, and no flash moves beside a failure, the HTML report SHALL
name it under the verdict, in the list of verdicts and in the rule set's section, by its applied
reading with its identifier in parentheses. Any other fail, and a pass, SHALL name none. The JSON
report SHALL stay as it is. Refer to ADR 0453.

#### Scenario: Every failure rests on a stricter side

- **WHEN** every failure of an Ofcom result rests on `ofcom-pacing-follows-from-the-count`
  alone
- **THEN** the HTML report writes "Every failure rests on the stricter side seizurecheck takes
  where the text is silent: the allowance applies only when the rises and the falls are both far
  enough apart (ofcom-pacing-follows-from-the-count)." under the verdict, in the list of verdicts
  and in the rule set's section

#### Scenario: A reading that leaves out a stated rule

- **WHEN** every failure of an ITU-R BT.1702-3 result rests on
  `red-flash-by-the-iso-definition`, whose lenient reading leaves out the red rule
- **THEN** the HTML report names no stricter side

#### Scenario: One failure rests on none

- **WHEN** a rule set has a failure that rests on a stricter side and one that rests on no
  interpretation
- **THEN** the HTML report names no stricter side

### Requirement: Flashes that move beside a failure leave the verdict without a stricter side

A failure counted pixel by pixel leaves out the flashes that move during it, which can be other
flashes. When one of their changes reaches outside its bounds, the verdict SHALL name no stricter
side, in the HTML report and in the summary. Refer to ADR 0453.

#### Scenario: Another flash moves beside the failure

- **WHEN** the one failure of an Ofcom result rests on `nine-frames-are-360-ms`, and during it a
  patch elsewhere in the picture flashes faster and moves
- **THEN** neither the HTML report nor the summary names a stricter side
