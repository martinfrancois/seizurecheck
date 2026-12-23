## MODIFIED Requirements

### Requirement: Summary on standard output

After a complete analysis, unless the JSON report goes to standard output, the command SHALL print
a plain-text summary to standard output. Its first line SHALL say whether the check fails or
passes with a symbol and a word, how many of the rule sets checked fail or pass, and the exit
code. One row per analysed rule set, in the order of `RULE_SETS`, SHALL give its short name and
its verdict as a symbol and a word. The summary SHALL NOT
call a video safe.

#### Scenario: A failing video

- **WHEN** a video whose whole frame flashes between black and white 10 times per second is
  checked with `--standard itu-r-bt1702-3`
- **THEN** the first line of standard output starts with "✘ Fails 1 of 1 rule set" and ends with
  "exit code 1"
- **AND** a row starts with "✘ ITU-R BT.1702-3  fail" and gives the luminance flash with its time
  span, "20 transitions a second (max 6)" and "100% of the frame (max 25%)"

#### Scenario: A video that passes fits one screen

- **WHEN** a grey video that never changes is checked under every rule set without a stated
  viewing condition
- **THEN** the summary takes 16 lines, each but the address lines at most 100 columns wide, and
  starts with "✔ Passes 6 of 6 rule sets"

### Requirement: Each finding in the summary

On a rule set's row the summary SHALL give the first failure with its time span, its kind, "relaxed
tier" for a failure under that tier, and each value it measured with the limit it broke, an area
with its region. Each warning SHALL take a row of its own with its time span and its area against
the limit it is over. The values come from the report crate, formatted as in the HTML report;
"max N" SHALL stand only where more than N fails.

#### Scenario: A pass through the relaxed tier

- **WHEN** a video whose whole frame flashes 4 times per second for 1 s with a change of 30 cd/m2
  is checked with `--standard nhk-jba-2020`
- **THEN** the NHK/JBA row says "pass"
- **AND** a row gives the warning with its time span, "flashing within the limits only under the
  relaxed tier" and "100% of the frame (limit 25%)"

#### Scenario: A relaxed-tier warning under a fail

- **WHEN** a video at 8 frames per second flashes 4 times per second over the whole frame with a
  change within the relaxed tier, and later 4 times per second over half of the frame with a
  change above 40 cd/m2, and is checked with `--standard nhk-jba-2020`
- **THEN** the NHK/JBA row says "fail" and gives "luminance flashes (relaxed tier)" with "8
  transitions a second (more than 6)" and "runs of more than 40 cd/m2 on 50% of the frame (max
  25%)"
- **AND** the warning of the relaxed tier speaks of the flashing of its time span and not of the
  video

#### Scenario: Scene changes

- **WHEN** a video's first failure under the NHK/JBA guideline is on scene changes of the whole
  frame
- **THEN** the failure gives "4+ scene changes a second (max 3)" and "largest scene change 100% of
  the frame (80% or more makes one)"
- **AND** the summary does not say "Limit: scene changes"
