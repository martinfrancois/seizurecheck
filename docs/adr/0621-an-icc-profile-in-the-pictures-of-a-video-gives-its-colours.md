---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, under martinfrancois's instruction to bring the milestones to version 1.0.0; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An ICC profile in the pictures of a video gives its colours

## Context and Problem Statement

The pictures of a Motion JPEG, JPEG-LS, JPEG 2000 or TIFF video are whole picture files, and each can hold an ICC
profile: a JPEG or JPEG-LS picture in its APP2 segments (ICC.1:2022, B.4), a TIFF in tag 34675, a JP2 in its colour
specification box (Rec. ITU-T T.800, I.5.3.3). A Motion JPEG 2000 track can hold that box in the `jp2h` box of its
sample entry. seizurecheck read none of them. It measured such a video as one without colour tags, and the report said
that the file states no colours ([issue 946](https://github.com/martinfrancois/seizurecheck/issues/946)). A profile with
another curve moves the light of dark and middle greys, so a flash could be missed. The same goes for still WebP files
joined into one, which FFmpeg reads as a video.

[ADR 0617](0617-a-video-with-an-icc-profile-is-measured-with-its-colours.md) has the rule for a profile beside the
pictures, in the track of an MP4 or MOV file. What does a profile inside the pictures mean?

## Decision Drivers

* A file with a profile states its colours, wherever the profile stands.
* An unknown curve must not get a verdict by the rule for untagged videos.
* A crafted file must not reach much code of our own.

## Considered Options

* The rule for a profile in the track
* No verdict for a video with a profile in its pictures
* Keep passing over the profile, and say so on the limits page

## Decision Outcome

Chosen option: "The rule for a profile in the track", because the same profile means the same in both places.

* A recognised profile ([ADR 0618](0618-an-icc-profile-is-recognised-by-its-primaries-and-curves.md)) gives the
  primaries and the transfer function. Any other gets no verdict.
* Every picture has to hold the profile of the first one, byte for byte. A video of which only some pictures hold
  one gets no verdict either.
* Where a track has a profile too, it has to state the same colours.

FFmpeg hands on the profile of a TIFF and a WebP picture. For a JPEG or JPEG-LS picture it joins the segments of the
whole packet. Where one is missing it hands on none, or the profile of the track, and of two profiles it hands on the
first, all without an error. A packet can hold two pictures, one for each field. So seizurecheck looks for the segments
in each packet itself. A packet gets no verdict where a part is missing, where it holds two profiles, or where one of
its two fields holds none.

FFmpeg passes over a profile in JPEG 2000. It can also stand beside the pictures: in the `jp2h` box, or in the header
of a Matroska, AVI or NUT stream and in the `glbl` box of a MOV file, to which FFmpeg copies that box. seizurecheck
reads it in each of these places. A MOV file with two profiles beside its pictures, or with sample entries that differ
in theirs, gets no verdict.

In a picture and in that header, seizurecheck looks for the colour specification boxes before the code stream. It
searches for the name of the box and does not follow the boxes around it. A reader goes by the first box of a method
it knows, and readers know different methods. So a profile beside any other colour specification box gets no verdict.
Where that header is a whole sample entry of a MOV track, its boxes are followed as
[ADR 0617](0617-a-video-with-an-icc-profile-is-measured-with-its-colours.md) says.

Deciding step of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): step 1c, as for a
profile in the track.

### Consequences

* Good, because the measured light is that of the colours the file states.
* Good, because no report says that such a file states no primaries and no transfer function.
* Bad, because a video with an unknown profile loses its verdict, also where every player its viewers use passes over
  the profile. We do not know how many players apply a profile inside the pictures. Exporting the video with colour tags
  and without a profile helps.
* Bad, because a JPEG picture whose embedded thumbnail holds another profile, or holds one alone, gets no verdict.
* Bad, because a JPEG 2000 picture with a profile, and beside it a number or code points for readers that know no
  profile, gets no verdict. We know of no program that writes such a video.
* Bad, because a JPEG 2000 video outside MXF that keeps R'G'B' or Y'CbCr with whole chroma and names its colours by a
  profile alone still gets no verdict. A profile does not count as a statement of which of the two the samples are
  ([ADR 0561](0561-jpeg-2000-with-whole-chroma-needs-a-file-that-says-what-it-is.md)). R'G'B' is read where the file
  states its matrix, as Matroska does.
* Bad, because the number of a colour space in a JPEG 2000 picture (sRGB, sYCC or grey) and the code points of its
  colours are still not read as colour tags. FFmpeg's encoder writes one of the three into every JP2 picture, whatever
  its colours are, so the number does not say much.
* Neutral, because the analysis version of every rule set goes up ([ADR
  0032](0032-tool-version-and-analysis-version-per-standard.md)): a video with a recognised profile was measured with
  the colours of television, so its verdict can change either way.

### Confirmation

`crates/seizurecheck-decode/tests/decode/picture_profiles.rs` decodes videos of all three codecs with the profile of
Display P3, with one that is not recognised, and with one that changes at the third picture. It also decodes Motion
JPEG with a profile in the first picture alone, in one of two fields, and with a part of the profile missing, also
beside a profile in the track, and JPEG 2000 with the profile in the sample entry, in the header of the stream, and with
another one in the track. JPEG-LS with a part missing and joined WebP files with an unknown profile are there too. The
tests of `crates/seizurecheck-decode/src/picture_profiles.rs`, `crates/seizurecheck-decode/src/mjpeg.rs`,
`crates/seizurecheck-decode/src/jpeg2000.rs` and `crates/seizurecheck-decode/src/mp4.rs` cover the comparison and the
searches.

## Pros and Cons of the Options

### The rule for a profile in the track

The profile in the pictures is read as one in the track, and every picture has to hold the same.

* Good, because one rule covers every place a profile can stand in.
* Bad, because seizurecheck searches the bytes of two formats itself.

### No verdict for a video with a profile in its pictures

seizurecheck refuses each file whose first picture holds a profile.

* Good, because it needs no comparison of the pictures.
* Bad, because a video of pictures with the common profile of sRGB would lose its verdict without a reason.

### Keep passing over the profile, and say so on the limits page

The colours stay those that the track states or the format implies.

* Good, because no file loses its verdict.
* Bad, because the report would state a pass on colours that the file contradicts.
