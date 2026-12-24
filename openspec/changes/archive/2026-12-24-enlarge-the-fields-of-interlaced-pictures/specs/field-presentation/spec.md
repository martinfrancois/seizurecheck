## ADDED Requirements

### Requirement: Fields of pictures of another size or other colours

The field presentation SHALL separate the fields of a picture as it is stored, and only then convert them to the
colours of the frames and enlarge them. The size, the shape and the colours may change from one picture to the next.
The bit depth, the field order and the duration SHALL stay the same.
The record is ADR 0622 (`docs/adr/0622-the-fields-of-a-picture-of-another-size-are-enlarged-each-on-its-own.md`).

#### Scenario: Pictures that grow

- **WHEN** interlaced pictures of 64 by 64 pixels whose fields have one colour each come before ones of 96 by 96
- **THEN** each field fills a frame of 96 by 96 pixels with its own colour

#### Scenario: Pictures that grow and change their colours

- **WHEN** the larger pictures are stored in BT.709 and the smaller ones in BT.601
- **THEN** each field has one colour, converted once to the colours of the frames

#### Scenario: An enlarged picture

- **WHEN** a caller takes the pictures of such a video from the decoder at the size of the largest one
- **THEN** the smaller ones have no known rows of their fields, and the field model refuses them
