---
status: accepted
date: 2026-12-23
decision-makers: ["implementing coding agent, under martinfrancois's instruction to bring the milestones to version 1.0.0; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The MXF track says what the samples of its JPEG 2000 pictures are

## Context and Problem Statement

The video of an IMF package is JPEG 2000 in MXF. The code stream says how many components a picture
has and at what size, and not what they are. The MXF track says that in its picture essence
descriptor: a CDCI descriptor stands for Y'CbCr and an RGBA descriptor for R'G'B' (SMPTE ST 377-1,
Annex F). An RGBA descriptor also states the code values of black and white, its lowest and highest
reference level. IMF Application 2E allows R'G'B' in full and in narrow range.

FFmpeg 9.0.3 hands on neither. Its JPEG 2000 decoder takes three components of one size for R'G'B'
(`get_siz` in `libavcodec/jpeg2000dec.c`), whatever the descriptor says, and its MXF reader does not
read the reference levels (`mxf_read_generic_descriptor` in `libavformat/mxfdec.c`). A test file of
Y'CbCr 4:4:4 with 12 bits, whose whole picture flashes seven times within 0.3 s in PQ, passed all six
rule sets: its luma was read as green, with neutral chroma as strong red and blue. It fails when
it is read as Y'CbCr. R'G'B' in narrow range was measured as full range.

The descriptor alone does not settle it. FFmpeg's MXF writer has only the CDCI descriptor and gives it
to R'G'B' too. It states the matrix of R'G'B' beside it where the frames have one, and a copy of bare
code streams states none. In a copy it states 16 bits, whatever the pictures have.

From where does seizurecheck take what the samples are?

## Decision Drivers

* A wrong reading of the colours can hide a flash, and nothing in the report shows it.
* The samples of a file that states what they are get a verdict on that statement.
* A guess about what the samples are gets no verdict.

## Considered Options

* Read the descriptors in the header of the MXF file
* Go by the colour tags FFmpeg hands on
* Refuse JPEG 2000 of three components of one size

## Decision Outcome

Chosen option: "Read the descriptors in the header of the MXF file", because they are where the file
says it, for Y'CbCr and R'G'B' alike.

* seizurecheck reads the sets between the header partition pack and the first picture. When every
  picture descriptor says the same, that counts. When one says something else, or is of a kind not
  read here, none counts, since seizurecheck does not follow which track each belongs to. None counts
  either when the partition is open, as its metadata can then differ from the final one in the footer.
* A CDCI descriptor stands for Y'CbCr where its track states a matrix that Y'CbCr has, and for R'G'B'
  where it states that of R'G'B'. Without a matrix it stands for nothing. FFmpeg reads the matrix.
* For Y'CbCr that FFmpeg took for R'G'B' while it opened the file, the decoder is asked for the Y'CbCr
  4:4:4 format of the depth of the code stream, not of the descriptor. FFmpeg accepts any format of
  enough bits and does not scale the samples up to it, so 12 bits in a format of 16 would be 16 times
  too dark. X'Y'Z', which FFmpeg knows by the profile of a digital cinema package, stays X'Y'Z'.
* For the same reason a JPEG 2000 frame of any container is refused where its format has more bits than
  the code stream and FFmpeg does not scale it, as Y'CbCr of 11 bits in a format of 12.
* When the descriptor is RGBA with components R, G and B, the reference levels give the range of
  R'G'B' frames, whatever the codec: 0 to 2^n - 1 is full, and 16 to 235, scaled to n bits, is narrow
  (Rec. ITU-R BT.2100, Table 9). Other levels count as a range the file does not state.
* A JPEG 2000 picture that FFmpeg still decodes as R'G'B' where no descriptor says R'G'B' is refused.
  That includes an RGBA descriptor whose components are X', Y' and Z', or R, G and B in another order:
  FFmpeg takes the first component for red and the third for blue, whatever their names. Filler after
  the three counts for nothing. bmx writes it to pad a pixel to whole bytes, which a code stream does
  not have.
* An RGBA descriptor that names no component stands for R, G and B, with the range its reference levels
  give at the one depth they fit. asdcplib, which wraps many IMF packages, wrote such descriptors up to
  version 2.13.0. X'Y'Z' under one is refused by the profile of its code stream or by colour tags of
  digital cinema.
* JPEG 2000 in MXF with one more component than its colours is refused. FFmpeg gives it as an opacity,
  and seizurecheck does not read a descriptor that says it is one. A component of zeros would show a
  white picture in place of a flash.

### Consequences

* Good, because JPEG 2000 in MXF is measured with the colours its track states.
* Bad, because an MXF file with JPEG 2000 and no usable descriptor in its header gets no verdict where
  the chroma is not subsampled. A file whose descriptor is only in its footer is such a file, and so is
  a copy of code streams to MXF by FFmpeg.
* Bad, because seizurecheck reads a part of the MXF header itself, beside FFmpeg.
* Bad, because pictures with whole chroma in another container are still read as R'G'B', FFmpeg's guess,
  where the container states no matrix. Where it states one that only Y'CbCr has, they are refused.
  MP4 and MOV can say it in a box of the JP2 format, which FFmpeg does not read
  ([issue 898](https://github.com/martinfrancois/seizurecheck/issues/898)).

* Bad, because X'Y'Z' would be read as R'G'B' where the descriptor names no component and neither the
  code stream nor the colour tags say digital cinema. `as-02-wrap` of asdcplib up to version 2.13.0
  writes such a file when it is given X'Y'Z' without colour options. The file then states BT.709.
* Neutral, because a fourth component in another container is still used as the opacity FFmpeg takes it
  for, as in every format with transparency.

### Confirmation

`crates/seizurecheck-decode/tests/decode/imf.rs` checks the tags, the range and the samples of the
fixtures, `crates/seizurecheck-cli/tests/imf.rs` the verdicts and the times of two that flash, and the
unit tests of `crates/seizurecheck-decode/src/mxf/picture_descriptor.rs` the reading of the header.

## Pros and Cons of the Options

### Read the descriptors in the header of the MXF file

A small reader walks the items of the header and reads five properties of the descriptors: the pixel
layout, the two reference levels, the label of the wrapping and the frame layout.

* Good, because it covers the samples and the range of R'G'B'.
* Bad, because the reader has to be kept right beside FFmpeg's.

### Go by the colour tags FFmpeg hands on

A matrix tag other than the identity would mean Y'CbCr.

* Good, because no new reader is needed.
* Bad, because a file does not have to state a matrix, and older IMF files state no colours at all.
* Bad, because the range of R'G'B' stays unknown.

### Refuse JPEG 2000 of three components of one size

Only pictures with subsampled chroma, which must be Y'CbCr, get a verdict.

* Good, because nothing can be read wrongly.
* Bad, because most IMF packages of films hold R'G'B' and would get no verdict.

## More Information

In a check by hand the first second of the IMF video track of Sol Levante, which Netflix publishes as
Open Content under CC BY 4.0, was read as R'G'B' in full range with P3 primaries and PQ, as its RGBA
descriptor with the levels 0 and 4095 of 12 bits says. The decision should be looked at again when
FFmpeg's decoder takes the descriptor over.
