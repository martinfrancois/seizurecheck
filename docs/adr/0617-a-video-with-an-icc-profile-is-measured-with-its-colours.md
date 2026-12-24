---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A video with an ICC profile is measured with its colours

## Context and Problem Statement

An MP4 or MOV video can state its colours with an embedded ICC profile, in a `colr` box of the type `prof` or
`rICC` in the sample entry of its track (ISO/IEC 14496-12:2015, 12.1.5; `prof` also in the
[QuickTime File Format](https://developer.apple.com/documentation/quicktime-file-format/color_parameter_atom)).
FFmpeg 9.0.3 hands the profile on and gives the pictures no colour tags for it. seizurecheck did not look at it.
It measured the video as one without colour tags, and the report said that the file states no colours
([issue 934](https://github.com/martinfrancois/seizurecheck/issues/934)). A profile with another curve moves the
light of dark and middle greys, so a flash could be missed.

FFmpeg writes such a file itself. Where a video is made from pictures with a profile and states its colours only
in part, FFmpeg writes the profile of the pictures (`mov_write_colr_tag` in `libavformat/movenc.c`).

Players differ. mpv can use the profile as the colours of the video (`use_embedded` in
`video/out/gpu/lcms.c`), Apple's ColorSync is what `prof` was made for, and `ffplay` ignores it by default.
[ADR 0611](0611-an-animated-webp-or-avif-with-an-icc-profile-is-measured-with-its-colours.md) has the rule for
animated images. What does a video with a profile get?

## Decision Drivers

* A file with a profile states its colours.
* An unknown curve must not get a verdict by the rule for untagged videos.
* The same profile means the same in an image and in a video.

## Considered Options

* The rule for animated images
* Follow the colour tags where a video has both, and the profile otherwise
* Keep passing over the profile, and say so in the report

## Decision Outcome

Chosen option: "The rule for animated images", because a profile states colours in a video as it does in an
image, and players that follow it show other light than those that do not.

* A recognised profile ([ADR 0424](0424-png-icc-profiles-are-recognised-by-their-contents.md)) gives the
  primaries and the transfer function. The matrix and the range come from the pictures, or from the rule for
  untagged videos, and the report names what the file left out.
* Any other profile gets no verdict, also beside complete colour tags. The message names the profile.
* A profile beside other primaries or another transfer function gives no verdict. The standard lets a file hold
  both and gives the order in which they stand a meaning, which FFmpeg does not hand on, and players do not agree.
  The gamma that PNG pictures state counts as another transfer function.
* Two profiles in one sample entry, and sample entries that do not all have the same one, give no verdict.

seizurecheck reads the boxes itself, as FFmpeg passes over the type `rICC` and keeps only the last profile. A
MOV file can hold a palette before the boxes of a sample entry. seizurecheck finds its end by the rule of FFmpeg.
It can also hold other bytes after the boxes, such as four bytes of 0, so the search ends where no box fits. A file
gets no verdict where the type `colr` stands in what is left: FFmpeg cuts a box that is too long and reads it.

Deciding step of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): step 1c, as
for an image with a profile.

### Consequences

* Good, because the measured light is that of the colours the file states.
* Good, because no report says that such a file states no primaries and no transfer function.
* Bad, because a video with an unknown profile loses its verdict, also where every player its viewers use passes
  over the profile. Exporting it with colour tags and without the profile helps.
* Bad, because an ICC profile inside the pictures of a Motion JPEG, JPEG 2000 or TIFF video, or in the `jp2h` box
  of a Motion JPEG 2000 track, is still not read
  ([issue 946](https://github.com/martinfrancois/seizurecheck/issues/946)).
* Neutral, because the analysis version of every rule set goes up
  ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)): a video with a recognised profile was
  measured with the colours of television, so its verdict can change either way.

### Confirmation

`a_video_is_measured_with_the_colours_of_its_icc_profile` in `crates/seizurecheck-cli/tests/reports.rs` puts both
profiles, in both types of box, into an MP4 and a MOV file without colour tags and checks the colours and the notes
of the report. The test after it checks that an unknown profile, two profiles, and a profile beside other colour
tags get no verdict. The tests in `crates/seizurecheck-decode/src/mp4.rs` cover which profile of a file counts and
what a MOV file adds to a sample entry. Those in `crates/seizurecheck-decode/src/icc.rs` cover colour tags and
the gamma of PNG pictures beside a profile.

## Pros and Cons of the Options

### The rule for animated images

One rule covers every file with a profile.

* Good, because no profile is passed over in silence.
* Bad, because the few profiles that are recognised leave many files without a verdict.

### Follow the colour tags where a video has both, and the profile otherwise

A video with complete colour tags would be measured by them, whatever the profile says.

* Good, because more files keep their verdict.
* Bad, because a player that follows the profile shows other light, and a flash that only it shows would be
  missed.

### Keep passing over the profile, and say so in the report

The verdict would come with a note that the profile was not applied.

* Good, because no file loses its verdict.
* Bad, because the report would state a pass on colours that the file contradicts.
