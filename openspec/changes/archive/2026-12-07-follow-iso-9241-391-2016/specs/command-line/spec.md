## MODIFIED Requirements

### Requirement: Summary on standard output

After a complete analysis, unless the JSON report goes to standard output, the command SHALL print
a plain-text summary to standard output. Its first line SHALL give the number of rule sets
checked, failing and passing, and the exit code. One line per analysed rule set SHALL give its
name, edition, analysis version and verdict in words. The summary SHALL NOT call a video safe.

#### Scenario: A failing video

- **WHEN** a video whose whole frame flashes between black and white 10 times per second is
  checked with `--standard itu-r-bt1702-3`
- **THEN** the first line of standard output is "1 rule set checked: 1 fails, 0 pass. Exit code
  1."
- **AND** a line names ITU-R BT.1702-3 with the verdict "fail"
- **AND** a line under it gives the luminance flash with its time span and "Annex 1, Guideline
  1", and the lines under that give at least 7 transitions in one second against the limit of 6,
  and 100% of the frame

#### Scenario: A video that passes fits one screen

- **WHEN** a grey video that never changes is checked under every rule set without a stated
  viewing condition
- **THEN** the summary takes 19 lines and 20 rows of a terminal 110 columns wide
