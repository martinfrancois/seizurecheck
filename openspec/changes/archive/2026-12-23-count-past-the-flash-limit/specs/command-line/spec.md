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
  checked with `--rule-set itu-r-bt1702`
- **THEN** the first line of standard output starts with "✘ Fails 1 of 1 rule set" and ends with
  "exit code 1"
- **AND** a row starts with "✘ ITU-R BT.1702-3  fail" and gives the luminance flash with its time
  span, "20 transitions a second (max 6)" and "100% of the frame (max 25%)"

#### Scenario: A video that passes fits one screen

- **WHEN** a grey video that never changes is checked under every rule set without a stated
  viewing condition
- **THEN** the summary takes 16 lines, or 17 for an animated image, each but the address lines at
  most 100 columns wide, and starts with "✔ Passes 6 of 6 rule sets"

### Requirement: Each finding in the summary

On a rule set's row the summary SHALL give the first failure with its time span, its kind, "relaxed
tier" for a failure under that tier, and each value it measured with the limit it broke, an area
with its region. Each warning SHALL take a row of its own with its time span and its area against
the limit it is over. The values come from the report crate, formatted as in the HTML report;
"max N" SHALL stand only where more than N fails.

#### Scenario: A pass through the relaxed tier

- **WHEN** a video whose whole frame flashes 4 times per second for 1 s with a change of 30 cd/m2
  is checked with `--rule-set nhk-jba`
- **THEN** the NHK/JBA row says "pass"
- **AND** a row gives the warning with its time span, "flashing within the limits only under the
  relaxed tier" and "100% of the frame (limit 25%)"

#### Scenario: A relaxed-tier warning under a fail

- **WHEN** a video at 8 frames per second flashes 4 times per second over the whole frame with a
  change within the relaxed tier, and later 4 times per second over half of the frame with a
  change above 40 cd/m2, and is checked with `--rule-set nhk-jba`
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

### Requirement: No analysis without the memory it needs

Before the analysis starts, the command SHALL estimate the memory the analysis needs in one pass
from the picture size, the selected rule sets and the stated frame rate. When the frames' estimate
exceeds the memory the analysis may take, the run SHALL end with exit code 3 before the analysis
starts and say on standard error the picture size, the memory needed, the memory there is and what
the user can do. Why:
`docs/adr/0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md`.

#### Scenario: A picture too large for the memory allowed

- **WHEN** a user runs `seizurecheck --memory 1GB` on a GIF whose screen is 8000 by 8000
  pixels
- **THEN** the exit code is 3
- **AND** standard output is empty
- **AND** standard error names the file, the picture size of 8000 by 8000 pixels, the memory the
  analysis needs, the 1.0 GB that `--memory` allows, a value of `--memory` that is enough, and
  `--rule-set`, and says there is no verdict

#### Scenario: An analysis that needs exactly the memory allowed

- **WHEN** the estimate equals the memory the analysis may take
- **THEN** the analysis starts

#### Scenario: An analysis that needs one byte more than allowed

- **WHEN** the estimate is one byte more than the memory the analysis may take
- **THEN** the run ends with exit code 3 before the analysis starts

#### Scenario: A small video within the memory allowed

- **WHEN** a user runs `seizurecheck --memory 1GB` on a video of 640 by 360 pixels at 20 frames
  per second whose centre flashes and fails
- **THEN** the exit code is 1
- **AND** standard error holds no memory warning

#### Scenario: The fields of an interlaced file do not fit

- **GIVEN** an interlaced file the field model admits, whose fields come more than 60 times a
  second
- **WHEN** the frames fit in the memory the analysis may take and the fields at twice the frame
  rate do not
- **THEN** the frames give the verdict, "Note" says that the fields were not measured and why,
  and "Not checked" names flashes between the two fields of an interlaced frame

#### Scenario: A raw DV file has the estimate of the same pictures in AVI

- **WHEN** a user runs `seizurecheck --memory 650MB` on a raw DV file of DV25 PAL, on an AVI file
  of the same pictures, and on a raw DV file of DV25 NTSC
- **THEN** standard error warns with about 0.7 GB and about 0.9 GB for both PAL files and about
  0.6 GB and about 0.8 GB for the NTSC file, and each analysis starts

### Requirement: A warning when video that flashes over the frame may not fit

When the estimate fits but a second estimate, from video that flashes over the whole frame, is
larger than the memory the analysis may take, the analysis SHALL start, and standard error SHALL
first give both estimates and the memory there is, and say that if memory runs short the system
may end the analysis with no verdict, no report and no message from seizurecheck. The warning
SHALL show control characters of the file name as escapes, as the reason for no verdict does.

#### Scenario: A small video between the two estimates

- **WHEN** a user runs `seizurecheck --memory 450MB` on that video, whose estimates are
  412,288,000 and 529,792,000 bytes
- **THEN** the exit code is 1 and standard output is the one the run with `--memory 1GB` gives
- **AND** standard error warns with both figures, shown as about 0.5 GB and about 0.6 GB, the 0.4 GB
  that `--memory` allows, that the system can end the run with no verdict, and a value of `--memory`
  that covers both estimates

#### Scenario: The second estimate exactly

- **WHEN** the memory the analysis may take equals the second estimate
- **THEN** the analysis starts with no warning

#### Scenario: One byte less than the second estimate

- **WHEN** the memory the analysis may take is one byte less than the second estimate and no less
  than the first
- **THEN** the analysis starts with the warning
