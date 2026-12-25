# field-presentation Specification Delta

## ADDED Requirements

### Requirement: Uncompressed Avid fields come in the order in which they are stored

A frame of `AVRn` or `AVUI` video that FFmpeg weaves from two fields SHALL count as interlaced. The field model SHALL
admit such frames in AVI, MP4 and MOV files under the timing rules of those containers, and SHALL show the field stored
first before the other. Refer to ADR 0624
(`docs/adr/0624-the-fields-of-uncompressed-avid-video-are-measured-in-the-order-they-are-stored.md`).

#### Scenario: A flash between the fields of uncompressed Avid video

- **GIVEN** 25 equal frames of `AVRn` video in AVI or `AVUI` video in AVI or MOV whose field stored first is
  white and whose other field is black in a patch of 40% of the picture
- **WHEN** the command checks the file under WCAG 2.3.1, with no option
- **THEN** it measures 50 field samples and the rule set fails on a failure found in the fields
- **AND** the JSON report gives `coded_order` as the origin of the field order

#### Scenario: The rows of the field stored first

- **GIVEN** `AVRn` video whose configuration names the bottom field with 1, or `AVUI` video of 486 rows
- **WHEN** it is decoded
- **THEN** its frames are bottom field first

#### Scenario: An uncompressed Avid track that states another order

- **GIVEN** a MOV track of `AVUI` video of 576 rows that states that the bottom field is shown first, and either of the
  two as the field coded first
- **WHEN** the command checks the file
- **THEN** it measures the top field first
- **AND** "Not checked" names flashes when a player shows the bottom field first

#### Scenario: Uncompressed Avid fields with the rows of each other

- **GIVEN** a MOV track of `AVUI` video of 576 rows that states that the bottom field is coded first and shown second
- **WHEN** the command checks the file
- **THEN** it measures the frames only and says why the fields were not measured

#### Scenario: Whole pictures

- **GIVEN** `AVUI` video whose atom `APRG` has the value 1
- **WHEN** it is decoded
- **THEN** its frames are progressive

#### Scenario: Two fields with an odd number of rows

- **GIVEN** `AVRn` or `AVUI` video that stores two fields and has an odd number of rows
- **WHEN** it is decoded
- **THEN** decoding ends at the first frame with a reason and without a verdict
