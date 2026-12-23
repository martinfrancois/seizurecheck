## ADDED Requirements

### Requirement: An animated image in the summary

The summary's line labelled "Video" SHALL give the length of an animated image that was repeated as a
loop, the length of the loop and the frames measured. A failure or a warning that ends after the first
pass SHALL say in which pass it lies and from when to when in the file. Why:
`docs/adr/0491-the-report-gives-the-length-of-an-animated-image-and-the-pass-of-each-time.md`.

#### Scenario: A looping GIF that fails in its second pass

- **WHEN** a looping GIF of 3 s fails from 3.3 s to 3.4 s
- **THEN** the line labelled "Video" starts with "0:03.00 long, analysed as a loop over 0:08.60"
- **AND** the failure says "in the second pass, 0:00.30 to 0:00.40 of the file"

#### Scenario: A time range that starts after the loop

- **WHEN** a user checks the same GIF with `--from 10`
- **THEN** the run gives no verdict and says that the loop the animated image is analysed as ends at
  0:08.60

## MODIFIED Requirements

### Requirement: A verdict for a time range says so

When the command checks a time range, the summary SHALL follow its first line with a value
labelled "Checked" that names the range, says where the check began to read, and says that the
verdicts say nothing about the rest of the file and that a check of the whole file can differ in
the range. When the range ends after the end of the file, the value SHALL say that the range ends
where the file ends, or for an animated image where the loop ends.

#### Scenario: The first line of the summary

- **WHEN** a user checks a video with `--to 2.5`
- **THEN** the first line gives the answer and the exit code, and the value labelled "Checked" on
  the lines after it is "0:00.00–0:02.50 only, read from 0:00.00; the verdicts say nothing about
  the rest of the file, and a check of the whole file can differ in this range"

#### Scenario: A range that ends after the file in the summary

- **WHEN** a user checks a video with `--to` after its end
- **THEN** the value labelled "Checked" says that the range ends where the file ends

#### Scenario: A range that ends after the loop of an animated image

- **WHEN** a user checks an animated image of 6 s with `--from 4.7 --to 20`
- **THEN** the value labelled "Checked" starts with "0:04.70–0:11.00 only, where the loop ends"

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
  span, "7+ transitions a second (max 6)" and "100% of the frame (max 25%)"

#### Scenario: A video that passes fits one screen

- **WHEN** a grey video that never changes is checked under every rule set without a stated
  viewing condition
- **THEN** the summary takes 16 lines, or 17 for an animated image, each but the address lines at
  most 100 columns wide, and starts with "✔ Passes 6 of 6 rule sets"

### Requirement: Animated image delays shown for 100 ms are listed

When the decoder gives frames of an animated image the 100 ms browsers show for a delay of 0 or a
short delay, each verdict SHALL list that as an interpretation, with the number of such frame
delays. Why:
`docs/adr/0224-a-looping-image-shows-a-short-frame-delay-for-100-ms-as-browsers-do.md`.

#### Scenario: A GIF of 10 ms frames

- **WHEN** a user checks a GIF of three frames of 10 ms each
- **THEN** every verdict lists the interpretation that 3 frame delays were 0 or so short that
  Chromium, Firefox and Safari show the frame for 100 ms

#### Scenario: An APNG whose frames state a delay of 0

- **WHEN** a user checks an APNG of two frames that each state a delay of 0
- **THEN** the file lasts 0.2 s, two frames of 100 ms, and the loop it is analysed as 5.2 s
- **AND** every verdict lists the interpretation that 2 frame delays were 0 or so short that browsers
  show them for 100 ms

### Requirement: A time range of the file

The command SHALL take `--from TIME` and `--to TIME` and then check only the frames whose time,
counted from the first frame of the file, is at least `--from` and at most `--to`. Without
`--from` the range SHALL start at the first frame, without `--to` or with one after the end it SHALL
run to the end of the file, and without either the command SHALL check the whole file. For an
animated image the end is that of the loop it is analysed as.

#### Scenario: A range without an end

- **WHEN** a user checks a video with `--from 4.7`
- **THEN** the JSON report's `time_range.to` is the length of the video

#### Scenario: A range that ends after the file

- **WHEN** a user checks an 11 s video with `--from 4.7 --to 20`
- **THEN** the exit code is 0 or 1 and the failures are those of `--from 4.7`
- **AND** the JSON report's `time_range.to` is 11 s, the length of the video
- **AND** the summary says that the range ends where the file ends

### Requirement: A time range the file does not have gets no verdict

The command SHALL exit with code 2, print nothing to standard output, write no report and say
why on standard error when a TIME can't be read, when the range ends where it starts or before,
when it starts at or after the end of the file (for an animated image, the end of its loop), or
when no frame starts in it.

#### Scenario: An empty or reversed range

- **WHEN** a user checks a video with `--from 3 --to 0:03.0` or with `--from 3 --to 2.9`
- **THEN** the exit code is 2
- **AND** standard error says that the time range ends where it starts, or before it starts

#### Scenario: A range past the end of the file

- **WHEN** a user checks a video with `--from` at or after its end
- **THEN** the exit code is 2
- **AND** standard error says where the time range starts and where the file ends

#### Scenario: A range in which no frame starts

- **WHEN** a user checks a video at 20 frames per second with `--from 1.01 --to 1.04`
- **THEN** the exit code is 2
- **AND** standard error says that no frame of the video starts inside the time range

#### Scenario: A range in which a field starts and no frame does

- **WHEN** a user checks a top-field-first video at 25 frames per second, which the field model
  admits, with `--from 0.14 --to 0.15`
- **THEN** the exit code is 2, though the bottom field of the frame from 0.12 s starts at 0.14 s

#### Scenario: A range after the field model stopped

- **GIVEN** an interlaced file whose field model stopped at 0.72 s
- **WHEN** a user checks it with `--from 0.80 --to 0.96`
- **THEN** the frames of the range give the verdict
- **AND** "Note" says that the fields were not measured, because the model stopped before the
  time range

#### Scenario: A time that can't be read

- **WHEN** a user checks a video with `--from 1:5`
- **THEN** the exit code is 2
- **AND** standard error says that `1:5` is not a time, naming seconds, minutes and seconds, and
  hours, minutes and seconds
