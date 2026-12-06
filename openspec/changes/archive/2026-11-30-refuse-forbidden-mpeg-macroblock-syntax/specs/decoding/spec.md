## ADDED Requirements

### Requirement: Dual prime outside a P picture is damage

The decoder SHALL end with a Damaged error when a macroblock of an MPEG-2 picture that is not a
P picture has dual-prime prediction (ITU-T H.262, 02/2000, 7.6.1). The command SHALL return exit
2 without a verdict or a fresh JSON or HTML report. Why:
`docs/adr/0309-the-pinned-ffmpeg-build-refuses-forbidden-mpeg-macroblock-syntax.md`.

#### Scenario: Dual prime in a B picture

- **WHEN** one macroblock of the B picture of an interlaced MPEG-2 stream has dual-prime
  prediction, in both directions, forward or backward
- **THEN** the decoder ends with Damaged after the first frame
- **AND** the command gives no verdict or fresh report

#### Scenario: Dual prime in a P picture and frame prediction in a B picture

- **WHEN** the same macroblock has dual prime in a P picture, or frame prediction in the B
  picture
- **THEN** every frame decodes

### Requirement: Skipped macroblocks that leave their place are damage

The decoder SHALL end with a Damaged error when the last slice of an MPEG-1 or MPEG-2 picture ends
in skipped macroblocks, when a slice of an MPEG-2 picture skips or runs over the end of its row
(ITU-T H.262, 02/2000, 6.1.2; ISO/IEC 11172-2:1993, 2.4.1), and when a slice of a B picture skips
macroblocks after an intra one (H.262, 02/2000, 6.3.17). The command SHALL return exit 2 without a
verdict or a fresh report. ADR 0309 says why.

#### Scenario: A picture ends in skipped macroblocks

- **WHEN** the last slice of a P or B picture of an MPEG-1 or MPEG-2 stream ends in an address
  increment that reaches or passes the end of the picture, with no macroblock after it
- **THEN** the decoder ends with Damaged
- **AND** the command gives no verdict or fresh report

#### Scenario: A skip or a slice leaves its place

- **WHEN** a slice of an MPEG-2 P picture skips or runs over the end of its row, the last slice
  ends in an increment one macroblock short of the picture end, or a slice of a B picture skips
  macroblocks after an intra one
- **THEN** the decoder ends with Damaged

#### Scenario: Skipped macroblocks between coded ones

- **WHEN** a slice of a P or B picture skips two macroblocks between two coded ones, or one
  slice of an MPEG-1 picture skips over the end of a row
- **THEN** every frame decodes

### Requirement: Macroblock stuffing in MPEG-2 is damage

The decoder SHALL end with a Damaged error when the macroblock stuffing code, which MPEG-1 has
and MPEG-2 has not, stands before a later address increment of a slice of an MPEG-2 picture
(ITU-T H.262, 02/2000, 6.3.17 and D.9.2). The command SHALL return exit 2 without a verdict or a
fresh report. Before the first address increment of a slice, seizurecheck's own reading of the slice
start refuses the stream as one it does not read, as it did before. ADR 0309 says why.

#### Scenario: The stuffing code before a later address increment

- **WHEN** the stuffing code stands before the second address increment of a slice of an MPEG-2
  P or B picture
- **THEN** the decoder ends with Damaged
- **AND** the command gives no verdict or fresh report

#### Scenario: The same pictures without the code and in MPEG-1

- **WHEN** the MPEG-2 pictures lack the code, or an MPEG-1 stream holds it
- **THEN** every frame decodes

### Requirement: An intra DC below its range is damage

The decoder SHALL end with a Damaged error when an MPEG-2 intra DC coefficient is below zero (ITU-T
H.262, 02/2000, 7.2.1: 0 to 2^(8 + intra_dc_precision) - 1) and when an MPEG-1 DC differential has 9
bits or more (ISO/IEC 11172-2:1993, 2.4.2.8: the sizes 0 to 8). The command SHALL return exit 2
without a verdict or a fresh report. ADR 0309 says why.

#### Scenario: An intra DC of -1

- **WHEN** the first luma block of an MPEG-2 I picture has the DC value -1, at a DC precision
  of 8 or of 10 bits, or its second luma block goes from 255 to -1 through a differential of 9
  bits, in MPEG-2 or in MPEG-1
- **THEN** the decoder ends with Damaged before any frame
- **AND** the command gives no verdict or fresh report

#### Scenario: An intra DC at the edges of its range

- **WHEN** the luma blocks of an I picture have the DC values 0 and 255 at 8 bits, or 0 and 1023
  at 10 bits
- **THEN** every frame decodes

#### Scenario: An MPEG-1 differential of 8 bits

- **WHEN** the first luma block of an MPEG-1 I picture reaches the DC value -1 through a
  differential of 8 bits
- **THEN** every frame decodes
