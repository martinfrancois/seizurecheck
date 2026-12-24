## MODIFIED Requirements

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

- **WHEN** something that frames of another size do not settle comes with the change of the shape, such as a
  picture header that states pixels that are not square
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

## ADDED Requirements

### Requirement: The fields of pictures that change are measured across the change

The command SHALL measure the fields of an interlaced video on, where its pictures change their size, their
shape or their colours, and SHALL read the fields in each way in which it reads the frames. All these readings
SHALL find the same fields, or there is no verdict. The fields SHALL end where the field order changes. The record
is ADR 0622 (`docs/adr/0622-the-fields-of-a-picture-of-another-size-are-enlarged-each-on-its-own.md`).

#### Scenario: A flash between the fields across the change

- **WHEN** the last four fields of interlaced BT.601 pictures of 64 by 64 pixels are in turn grey and black, and so
  are the first four of BT.709 ones of 96 by 96 that follow
- **THEN** every rule set gives a fail for a flash found in the fields, which neither part gets on its own

#### Scenario: A flash between the fields of one part

- **WHEN** the fields of one part are in turn in a red and in another colour for a second, and larger black pictures,
  other colours or another shape come before or after it
- **AND** more than a second of still pictures lies before a change of the colours, where the part has no flash in its
  own colours and one in those after the change
- **THEN** each rule set gives the verdict it gives for that part on its own

#### Scenario: Progressive pictures follow

- **WHEN** larger progressive pictures follow a second of such fields
- **THEN** the frames are measured to the end, and the rule sets give a fail for the flash found in the fields
- **AND** the report says that the fields were measured up to 1 s and that a progressive picture follows
