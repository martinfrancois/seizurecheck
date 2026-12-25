# field-presentation Specification Delta

## ADDED Requirements

### Requirement: Motion JPEG fields come in the order in which they are coded

A Motion JPEG frame that FFmpeg weaves from two fields SHALL count as interlaced. The field model SHALL admit such
frames in AVI, MP4 and MOV files under the timing rules of those containers, and SHALL show the field coded first
before the other. Refer to ADR 0623 (`docs/adr/0623-the-fields-of-motion-jpeg-are-its-pictures-in-order.md`).

#### Scenario: A flash between the fields of Motion JPEG

- **GIVEN** 25 equal Motion JPEG frames whose first coded field is white and whose other field is black in a patch of
  40% of the picture, in AVI or MOV
- **WHEN** the command checks the file under WCAG 2.3.1, with no option
- **THEN** it measures 50 field samples and the rule set fails on a failure found in the fields
- **AND** the JSON report gives `coded_order` as the origin of the field order

#### Scenario: Motion JPEG format B and one picture for both fields

- **GIVEN** the same frames in Motion JPEG format B, or with Avid's codec tag `AVRn` and one picture for both fields
- **WHEN** the command checks the file
- **THEN** the rule set fails on a failure found in the fields too

#### Scenario: The container states the other order for Motion JPEG

- **GIVEN** a MOV track that states that the top field is coded first and the bottom field shown first
- **WHEN** the command checks the file
- **THEN** it measures the top field first
- **AND** "Not checked" names flashes when a player shows the bottom field first

#### Scenario: Motion JPEG fields with the rows of each other

- **GIVEN** a MOV track that states that the bottom field is coded first and shown second, or pictures that FFmpeg turns
  upside down because of a comment in them
- **WHEN** the command checks the file
- **THEN** it measures the frames only and says why the fields were not measured

#### Scenario: One picture a frame

- **GIVEN** a Motion JPEG file whose packets each hold one picture with all the rows of the frame
- **WHEN** it is decoded
- **THEN** its frames are progressive

#### Scenario: Pictures the decoder does not show whole

- **GIVEN** a Motion JPEG file whose packets hold a picture that FFmpeg does not show and that is no smaller preview,
  one field alone in format B, two fields coded as JPEG-LS, a change of the field that comes first, or no picture header
- **WHEN** it is decoded
- **THEN** decoding ends at the first frame with a reason and without a verdict
