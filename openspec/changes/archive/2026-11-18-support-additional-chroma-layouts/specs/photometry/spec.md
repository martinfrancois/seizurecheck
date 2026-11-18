## MODIFIED Requirements

### Requirement: Subsampled chroma is repeated

Each pixel SHALL take the chroma sample at its column and row divided by the layout's block
width and height, rounded down. Blocks are two by one for 4:2:2, two by two for 4:2:0, four by
one for 4:1:1, four by four for 4:1:0, and one by two for 4:4:0. No value is interpolated and
field order does not change this rule. ADR 0246 extends the interpretation of ADR 0056.

#### Scenario: Four pixels share one chroma sample

- **WHEN** a 4:2:0 frame of 4 by 2 pixels has the Cr samples 240 and 128
- **THEN** the four pixels of the left half are converted with Cr 240
- **AND** the four pixels of the right half are converted with Cr 128

#### Scenario: A partial four-pixel block at an odd edge

- **WHEN** a 5 by 5 frame uses 4:1:0 chroma
- **THEN** columns 0 through 3 and rows 0 through 3 share the first chroma sample
- **AND** column 4 uses the second chroma column and row 4 uses the second chroma row

#### Scenario: Horizontal and vertical subsampling remain distinct

- **WHEN** a 5 by 5 frame uses 4:1:1 chroma
- **THEN** every row uses its own two chroma samples
- **WHEN** it uses 4:4:0 chroma
- **THEN** every column uses its own sample and adjacent pairs of rows share one chroma row
