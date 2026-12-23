# Spec Delta

## ADDED Requirements

### Requirement: JPEG 2000 in MXF is read as the track describes it

The decoder SHALL take from the picture essence descriptors in a closed header of an MXF file, with
the matrix they state, whether JPEG 2000 pictures are Y'CbCr or R'G'B', and from the reference levels
of an RGBA descriptor the range of R'G'B'. It SHALL refuse a picture that FFmpeg decodes as R'G'B'
where they state no R'G'B' or name other components than R, G, B, and one with a fourth component. Why:
`docs/adr/0482-the-mxf-track-says-what-the-samples-of-its-jpeg-2000-pictures-are.md`.

#### Scenario: Y'CbCr 4:4:4

- **WHEN** an MXF file with a CDCI descriptor holds JPEG 2000 of 12 bits whose three components have
  one size, tagged BT.2020 and PQ, and its luma changes between the levels 1656 and 2008 in each frame
- **THEN** the frames are Y'CbCr with those levels of luma and the BT.2020 matrix, and every rule set
  fails the file

#### Scenario: The range of R'G'B'

- **WHEN** an MXF file with an RGBA descriptor of 12 bits has the reference levels 0 and 4095, and
  another the levels 256 and 3760
- **THEN** the frames of the first are R'G'B' in full range and those of the second in narrow range

#### Scenario: Filler, or no names

- **WHEN** the RGBA descriptor has filler after R, G and B, or names no component, and has the reference
  levels 256 and 3760
- **THEN** the frames are R'G'B' in narrow range

#### Scenario: Another kind of picture

- **WHEN** the RGBA descriptor names the components X', Y' and Z', or B, G and R, or a CDCI descriptor
  states no matrix, and FFmpeg decodes R'G'B'
- **THEN** decoding ends with an error that says seizurecheck cannot tell the colours, and no frame is
  yielded

#### Scenario: A component beside the colours

- **WHEN** JPEG 2000 in an MXF file has four components
- **THEN** decoding ends with an error that says seizurecheck does not read the video, and no frame is
  yielded

#### Scenario: R'G'B' under the descriptor of Y'CbCr

- **WHEN** a CDCI descriptor states the matrix of R'G'B', as FFmpeg's writer does
- **THEN** the frames are R'G'B' in the range the file states

#### Scenario: Another depth in the descriptor

- **WHEN** the CDCI descriptor states 16 bits for pictures of 12 bits
- **THEN** the frames have the samples of 12 bits

### Requirement: JPEG 2000 samples at the scale of their format

The decoder SHALL refuse JPEG 2000 video in any container where FFmpeg puts the samples into a format
of more bits without scaling them, and where FFmpeg decodes R'G'B' in a container other than MXF that
states a matrix of Y'CbCr. Why:
`docs/adr/0482-the-mxf-track-says-what-the-samples-of-its-jpeg-2000-pictures-are.md`.

#### Scenario: Samples of 11 bits

- **WHEN** a JPEG 2000 picture has 11 bits a sample, which FFmpeg puts into a format of 12 bits
- **THEN** decoding ends with an error that names the 11 bits, and no frame is yielded

#### Scenario: Y'CbCr 4:4:4 in MOV

- **WHEN** a MOV file with the BT.2020 matrix holds JPEG 2000 of three components of one size
- **THEN** decoding ends with an error that says seizurecheck cannot tell the colours

### Requirement: JPEG 2000 with a picture for each field

The decoder SHALL refuse JPEG 2000 video at the first packet that holds two code streams, of which
FFmpeg decodes only the first. It SHALL refuse an MXF file with JPEG 2000 video when a picture
descriptor in its header says that each item holds one field or that the fields are stored apart. Why:
`docs/adr/0483-jpeg-2000-with-a-picture-for-each-field-is-refused.md`.

#### Scenario: The two fields of a frame in one packet

- **WHEN** each packet of an MXF file holds a grey picture and after it a black or a white one
- **THEN** decoding ends with an error that names the two pictures in one packet, no frame is yielded,
  and the file is not called damaged

#### Scenario: One field in each packet

- **WHEN** the label of an MXF track says that each item holds one field of a frame
- **THEN** opening fails with an error that says each field is a picture of its own

### Requirement: A composition playlist is named

The decoder SHALL refuse the composition playlist of an IMF or a digital cinema package with an error
that names it and says what to check instead, and SHALL NOT open the files the playlist names. Why:
`docs/adr/0481-a-composition-playlist-is-refused-by-name.md`.

#### Scenario: An IMF package

- **WHEN** an XML file is opened whose first element is a composition playlist of SMPTE ST 2067-3
- **THEN** opening fails, and the error says to check an export of the whole composition or each MXF
  video track file

#### Scenario: A digital cinema package

- **WHEN** an XML file is opened whose first element is a composition playlist of SMPTE ST 429-7
- **THEN** opening fails, and the error says that the pictures of the package are in CIE XYZ and to
  export a video file
