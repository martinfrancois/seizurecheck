# command-line Specification Delta

## ADDED Requirements

### Requirement: A picture shape that changes partway

The command SHALL analyse a video whose picture changes its shape in frames of the shape of the screen. The
rule sets with a window SHALL get each picture with black beside it, or stretched with `--shown-at`, and the others
SHALL get it stretched, each
group in a reading of its own that its verdicts name in an interpretation. When either reading gives no
verdict, there SHALL be none for any rule set. A file of one shape SHALL be read once. The record is ADR 0613.

#### Scenario: A flash that spans the change of the shape

- **WHEN** the whole picture changes between black and grey seven times in 0.7 s, and goes from 64 by 48 to 96 by
  64 pixels after the third time
- **THEN** every rule set gives a fail
- **AND** WCAG and Trace list `pictures-of-several-shapes-fitted-into-the-screen`, and the others
  `pictures-of-several-shapes-stretched`

#### Scenario: A flash in a portrait part

- **WHEN** a block, a small block or the top 30 % of a portrait picture flashes for two seconds, and black
  landscape pictures come before or after it
- **THEN** each rule set gives the verdict it gives for the portrait part on its own

#### Scenario: A flash at the area limit in a portrait part

- **WHEN** 7,663 or 7,665 pixels of a picture of 360 by 640 pixels flash for two seconds, where a quarter of the
  10 degree field is 7,663.75 pixels, and black landscape pictures come before or after it
- **THEN** WCAG 2.3.1 gives a pass for the first and a fail for the second, as for the portrait part on its own

#### Scenario: Another reason to refuse the file

- **WHEN** something that frames of another size do not settle comes with the change of the shape, such as pictures
  that are interlaced
- **THEN** there is no verdict for any rule set, the message names that reason, and no report is written

#### Scenario: A screen given by its diagonal

- **WHEN** a user checks a video whose shape changes with `--screen 27in`
- **THEN** there is no verdict, and the message asks for the width and height of the screen

#### Scenario: A near screen

- **WHEN** a user checks a video whose shape changes with `--screen 480x270mm --distance 600mm`, where stripes
  stretched to the frame can get wider than the pattern rules count
- **THEN** there is no verdict, and the message says so
- **AND** WCAG and Trace alone give one

#### Scenario: A size on a web page

- **WHEN** a user checks a video whose shape changes with `--shown-at 1920x1080px`
- **THEN** every rule set gets each picture stretched to that shape

#### Scenario: Frames that need too much memory

- **WHEN** the frames of the shape of the screen need more memory than the analysis may take
- **THEN** there is no verdict, and the message says how much they need

#### Scenario: Frames larger than any picture

- **WHEN** the frames of that shape would have more than 268,435,455 pixels
- **THEN** there is no verdict, and the message says so
