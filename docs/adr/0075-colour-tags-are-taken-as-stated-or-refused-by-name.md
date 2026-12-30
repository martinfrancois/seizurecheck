---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Colour tags are taken as stated or refused by name

Narrowed by
[ADR 0192](0192-a-stream-whose-parameter-sets-describe-the-colours-differently-is-not-read.md):
an H.264 or HEVC stream whose sequence parameter sets describe the colours in more than one way
is not read, because FFmpeg can give its frames the tags of another set than their own.

Narrowed by
[ADR 0196](0196-frames-of-other-codecs-get-a-verdict-only-where-their-headers-describe-the-colours-alike.md):
the same holds for an AV1, MPEG-4 Part 2, PNG or Motion JPEG stream whose headers describe the
colours in more than one way.

Narrowed by
[ADR 0197](0197-a-stream-gets-a-verdict-on-its-alternative-transfer-function-only-where-every-part-carries-it.md):
the transfer function of an alternative transfer characteristics message is taken only where
every coded video sequence of an H.264 or HEVC stream carries the same message (for H.264 by
ADR 0201).

Narrowed by [ADR 0249](0249-map-smpte432-to-p3-d65.md): SMPTE432 maps to the
P3-D65 primaries now described by the core; other colour properties remain independent.

Narrowed by [ADR 0260](0260-fcc-is-an-independent-matrix-with-stated-primaries.md): FCC uses its own matrix with supported stated
primaries; absent FCC primaries are refused.

Narrowed by [ADR 0275](0275-ycgco-uses-its-equal-depth-integer-inverse.md): equal-depth YCgCo
is accepted with supported stated primaries; its other colour properties remain independent.

Narrowed by [ADR 0278](0278-cinema-white-p3-keeps-independent-colour-tags.md): SMPTE431 maps to cinema-white P3 independently of other tags; analysis refuses its HLG combination.

Narrowed by [ADR 0279](0279-bt2020-constant-luminance-keeps-its-reconstruction-curve.md): matrix 10 is accepted with an explicit transfer code 1, 6, 14 or 15; supported primaries remain independent and a missing transfer is refused.

Narrowed by [ADR 0332](0332-content-that-states-a-display-gamma-of-2-2-is-measured-with-that-power.md):
the gamma 2.2 of transfer code 4 is a transfer function of its own and no longer one of the SDR
television curves; the gamma 2.8 of code 5 stays among them.

Narrowed by [ADR 0346](0346-a-png-that-states-a-gamma-ffmpeg-names-no-transfer-function-for-gets-no-verdict.md):
a PNG whose frames carry no transfer tag is not filled in as sRGB when its `gAMA` chunk states a
gamma; it got no verdict until ADR 0441.

Narrowed by [ADR 0441](0441-a-png-that-states-a-gamma-is-measured-with-that-exponent-and-on-the-srgb-curve.md):
a PNG whose `gAMA` chunk states a gamma is measured with that power and on the sRGB curve,
and also with FFmpeg's display gamma and on a television where FFmpeg's tag names one.

Narrowed by [ADR 0440](0440-a-container-and-a-stream-that-describe-the-colours-differently-get-no-verdict.md):
a file whose container states another value for a colour property than the frames are measured
with gets no verdict.

Narrowed by [ADR 0506](0506-the-full-range-an-avc-intra-stream-states-is-not-followed.md): the full
range that AVC-Intra states in its own parameter set is not followed.

Narrowed by [ADR 0562](0562-an-animated-image-without-colour-tags-is-read-as-srgb.md): an animated
image without colour tags is read as sRGB also where it stores Y'CbCr.

Narrowed by [ADR 0617](0617-a-video-with-an-icc-profile-is-measured-with-its-colours.md): where an MP4 or MOV
video has an ICC profile, missing primaries and a missing transfer function come from the profile. The
matrix and the range follow the rule of this record.
[ADR 0611](0611-an-animated-webp-or-avif-with-an-icc-profile-is-measured-with-its-colours.md) does the same for an
animated WebP or AVIF, with the matrix and the range of ADR 0562 where the pictures state none,
[ADR 0424](0424-png-icc-profiles-are-recognised-by-their-contents.md) for an animated PNG, and [ADR 0621](0621-an-icc-profile-in-the-pictures-of-a-video-gives-its-colours.md) for a
profile inside the pictures of a video.

## Context and Problem Statement

A frame of the analysis core carries a colour description: primaries, transfer function, matrix
and range. A file states each of the four with a tag, or leaves it out.
[ADR 0042](0042-photometric-model-per-standard-and-content-type.md) decided how a file without
tags is read: Y'CbCr as SDR video with the BT.709 matrix above 576 lines and BT.601 otherwise,
R'G'B' as sRGB. It left open what happens to a tag the core has no value for, and which
primaries and range a file gets that states neither. What does the decoder do with each tag?

## Decision Drivers

* A wrong colour description gives a wrong luminance and so a wrong verdict.
* A report must be able to say which parts of the description the file stated and which were
  filled in, because the filled-in parts are an interpretation.
* A file must never be analysed with a colour description seizurecheck made up for a tag it does not
  know.

## Considered Options

* Take each stated tag as it is, refuse a tag without a counterpart, and fill in missing tags by
  a fixed rule
* Map unknown tags to the nearest known one
* Refuse every file with a missing tag
* Read every file as BT.709

## Decision Outcome

Chosen option: "Take each stated tag as it is, refuse a tag without a counterpart, and fill in
missing tags by a fixed rule", because it never analyses with a description the file contradicts,
and it still reads the many files that state nothing.

Stated tags:

* Matrix: BT.709, BT.601 (both of its tags) and BT.2020 non-constant luminance. Any other matrix
  tag is refused by name, among them constant-luminance BT.2020, YCgCo and ICtCp.
* Primaries: BT.709, the 525-line and the 625-line set of BT.601, and BT.2020. SMPTE 240M counts
  as the 525-line set, which has the same values. Any other is refused by name, among them
  Display P3 and DCI-P3.
* Transfer function: the SDR television curves count as one (BT.709, BT.601, SMPTE 240M, gamma
  2.2 and 2.8, BT.2020 at 10 and 12 bits), then sRGB, PQ and HLG. Any other is refused by name,
  among them linear light and the logarithmic curves.
* Range: narrow or full, as stated.
* R'G'B' has the identity matrix whatever the matrix tag says, also when the tag is a number
  without a name. The matrix tag of an R'G'B' picture is never a reason to refuse it.
* A number the bindings have no enumerator for is refused as that number. MPEG-2 and Matroska
  store a tag in a whole byte or more, and FFmpeg hands the number on unchecked. The decoder
  reads each tag as the integer it is stored as, because the bindings declare the tags as Rust
  enumerations, and a number outside an enumeration must never be read as one. The lists of
  enumerators the decoder looks a number up in are written out in `src/ffi/mod.rs`. A tag
  FFmpeg knows and a list lacks is refused by its number instead of its name, so a gap in a
  list never lets a file through.

Missing tags, an interpretation in the sense of the glossary:

* Matrix of Y'CbCr: BT.709 above 576 lines, BT.601 otherwise, as ADR 0042 set.
* Primaries of Y'CbCr: the ones of the system the matrix belongs to. With a stated BT.601 matrix,
  its tag says which of the two sets. Without a matrix tag, a file of exactly 576 lines gets the
  625-line set and a smaller one the 525-line set.
* Transfer function: SDR video for Y'CbCr, sRGB for R'G'B'.
* Range: narrow for Y'CbCr, full for R'G'B'.

`VideoInfo::tagged` says for each of the four whether the file stated it.

### Consequences

* Good, because a report can list the filled-in properties as the interpretation they are.
* Good, because a Display P3 or a linear-light file is refused with the tag's name and never
  measured with the wrong primaries or curve.
* Bad, because wide-gamut files from phones, which often carry Display P3 tags, are refused until
  the core has those primaries.
* Bad, because a PAL-sized file with wrong or missing tags is read as BT.601 although some are
  BT.709. The [five programs compared below](#more-information) also read a PAL-sized file
  without a matrix tag as BT.601.

### Confirmation

The unit tests in `crates/seizurecheck-decode/src/colour.rs` hold one case per tag and the three cases
around 576 lines. `stated_colour_tags_are_taken_as_stated`,
`a_ycbcr_file_without_tags_is_read_by_its_height` and
`an_rgb_file_without_tags_is_read_as_full_range_srgb` in `tests/decode/facts.rs` and
`colour_tags_without_a_description_are_refused_by_name` in `tests/decode/refusals.rs` check the
same on files. `a_colour_tag_number_without_a_name_is_refused_as_that_number` in the same file
decodes an MPEG-2 stream whose primaries tag is 200.

## Pros and Cons of the Options

### Take each stated tag as it is, refuse a tag without a counterpart, and fill in missing tags by a fixed rule

A known tag becomes the core's value, an unknown one is an error that names it, and a missing one
is filled in by content type and frame height.

* Good, because every colour description a frame carries is either stated by the file or listed
  as filled in.
* Bad, because some files that every player shows are refused.

### Map unknown tags to the nearest known one

Display P3 would be read as BT.709, linear light as sRGB, and so on.

* Good, because more files would be analysed.
* Bad, because the luminance of saturated colours would be wrong by an amount nobody stated, and
  the verdict would not say so.

### Refuse every file with a missing tag

Only a file that states all four properties would be analysed.

* Good, because nothing would be filled in.
* Bad, because most GIF, MPEG-2 and older H.264 files state none, and they are the files seizurecheck
  is for.

### Read every file as BT.709

Tags would be ignored.

* Good, because it is the simplest rule.
* Bad, because a BT.601 or BT.2020 file would get wrong luminance, and HDR could not be told from
  SDR.

## More Information

Cutting the black bars off a film can leave a 1280x534 picture. If the Y'CbCr video has no
matrix tag, seizurecheck uses BT.601 because the picture has only 534 lines. mpv uses BT.709
because the picture is 1280 pixels wide.

The [player comparison in issue 1168](https://github.com/martinfrancois/seizurecheck/issues/1168)
records the rules martinfrancois found in each program's source on 2026-12-27.

| Program | Matrix for 1280x534 | When the program uses that matrix |
| --- | --- | --- |
| Chromium | BT.601 | Height below 720 lines |
| Firefox | BT.601 | Height below 720 lines |
| VLC | BT.601 | Height up to 576 lines |
| SDL 2 in automatic mode | BT.601 | Height up to 576 lines |
| mpv | BT.709 | Width of at least 1280 pixels or height above 576 lines |

Chromium leaves VP9, AV1 and AV2 out of this rule. How it reads them without a matrix tag was
not checked.

seizurecheck keeps the 576-line rule because it agrees with four of the five programs for
1280x534. Using BT.709 at widths of 1280 pixels or more would match only mpv for that picture.

From 577 to 719 lines, Chromium and Firefox use BT.601. seizurecheck, VLC, SDL 2 and mpv use
BT.709. The effect of these differences on verdicts has not been measured.
