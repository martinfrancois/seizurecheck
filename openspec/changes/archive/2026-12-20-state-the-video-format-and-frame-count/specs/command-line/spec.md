## MODIFIED Requirements

### Requirement: Summary on standard output

After a complete analysis, unless the JSON report goes to standard output, the command SHALL print
a plain-text summary to standard output. Its first line SHALL say whether the check fails or
passes with a symbol and a word, how many of the rule sets checked fail or pass, and the exit
code. One row per analysed rule set, in the order of `RULE_SETS`, SHALL give its short name and
its verdict as a symbol and a word. The summary SHALL NOT call a video safe.

#### Scenario: A failing video

- **WHEN** a video whose whole frame flashes between black and white 10 times per second is
  checked with `--standard itu-r-bt1702-3`
- **THEN** the first line of standard output starts with "✘ Fails 1 of 1 rule set" and ends with
  "exit code 1"
- **AND** a row starts with "✘ ITU-R BT.1702-3  fail" and gives the luminance flash with its time
  span, "7+ transitions a second (max 6)" and "100% of the frame (max 25%)"

#### Scenario: A video that passes fits one screen

- **WHEN** a grey video that never changes is checked under every rule set without a stated
  viewing condition
- **THEN** the summary takes 16 lines, each but the address lines at most 100 columns wide, and
  starts with "✔ Passes 6 of 6 rule sets"

## ADDED Requirements

### Requirement: The Video line of the summary

Below the rows of the rule sets, a footer line labelled "Video" SHALL give the frames measured,
the duration, the frame size, the frame rate, the scan, the codec and the container, in the words
of the HTML report.

#### Scenario: The line of an interlaced MXF file

- **WHEN** a user checks a file of 25 MPEG-2 frames in MXF at 25 frames per second, top field
  first, 100 by 64 pixels
- **THEN** the line labelled "Video" reads "25 frames over 0:01.00, 100×64, 25 fps, top field
  first, mpeg2video in mxf"

#### Scenario: The line of a time range

- **WHEN** a user checks an 11 s file with `--from 4.7 --to 20`
- **THEN** the line labelled "Video" gives the frames measured and "file 0:11.00 long"
