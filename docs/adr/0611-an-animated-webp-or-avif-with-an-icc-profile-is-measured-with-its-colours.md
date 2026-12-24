---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An animated WebP or AVIF with an ICC profile is measured with its colours

Narrowed by [ADR 0617](0617-a-video-with-an-icc-profile-is-measured-with-its-colours.md): the profile of a file with
another major brand is read too.

Narrowed by [ADR 0618](0618-an-icc-profile-is-recognised-by-its-primaries-and-curves.md): each profile that means
sRGB or Display P3 is recognised.

## Context and Problem Statement

An animated WebP or an AVIF image sequence can state its colours with an embedded ICC profile. FFmpeg
9.0.3 does not turn the profile into colour tags. So seizurecheck measured such a file by the rule for
untagged images ([ADR 0562](0562-an-animated-image-without-colour-tags-is-read-as-srgb.md)), and the
report said that the file states no colours. A linear profile moves the light of every grey, so a flash
could be missed ([issue 916](https://github.com/martinfrancois/seizurecheck/issues/916)).
[ADR 0424](0424-png-icc-profiles-are-recognised-by-their-contents.md) answers this for PNG. What does an
animated WebP or AVIF with a profile get?

## Decision Drivers

* A file with a profile states its colours.
* An unknown curve must not get a verdict by the rule for untagged files.
* The same profile means the same in each image format.

## Considered Options

* Recognise the profiles that a PNG may have
* Refuse every file with a profile
* Read the curves and primaries out of any profile

## Decision Outcome

Chosen option: "Recognise the profiles that a PNG may have", because their colours are known exactly and
one rule then covers all image formats.

* The profile gives the primaries and the transfer function: BT.709 or P3-D65, with the sRGB curve.
* The matrix and the range say how the samples are stored. They come from the pictures, or from ADR 0562
  where the pictures leave them out.
* Any other profile gets no verdict, and the message names the profile.
* A profile beside other primaries or another transfer function gives no verdict, whether the pictures state
  those or the container does. Nothing in the file says which one a viewer follows.

The [WebP container specification](https://developers.google.com/speed/webp/docs/riff_container) keeps
the profile in an `ICCP` chunk before the pictures, announces it in the header, and lets a reader ignore a
second one, so the first counts. seizurecheck reads the chunks itself, as FFmpeg does not find every
contradiction:

* A profile that the header does not announce gives no verdict. libwebp gives viewers none, and FFmpeg hands
  it on.
* A profile after the pictures gives no verdict. libwebp gives it to viewers, and FFmpeg drops it.
* An announced profile that is not there counts as none, as no viewer can have one.

In an AVIF the profile is in a `colr` box of the type `prof` or `rICC` in the sample entry of the track
(ISO/IEC 14496-12:2015, 12.1.5). FFmpeg hands on only the type `prof` and only the last one, so seizurecheck
reads the boxes itself. A sample entry with two profiles, and sample entries that do not all have the same
one, give no verdict.

An AVIF image sequence is told by its major brand `avis`. A file with another major brand is read as a video,
whose profile is not read ([issue 934](https://github.com/martinfrancois/seizurecheck/issues/934)).

A GIF can hold a profile in an application extension. No browser is known to apply one, so a GIF is read
as one without colour tags.

Deciding step of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): step 1c, as
for a PNG with a profile.

### Consequences

* Good, because the measured light is that of the colours the file states, and the report no longer says
  that they are missing.
* Bad, because a file with another profile gets no verdict, also where that profile describes sRGB in
  other bytes ([issue 935](https://github.com/martinfrancois/seizurecheck/issues/935)). Exporting it without a
  profile, converted to sRGB, helps.
* Bad, because a profile in an ordinary video is still not read
  ([issue 934](https://github.com/martinfrancois/seizurecheck/issues/934)).
* Neutral, because the analysis version of every rule set goes up
  ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)): the primaries of Display P3
  change the luminance of colours and the share of saturated red, so a verdict can change either way.

### Confirmation

`an_animated_webp_or_avif_is_measured_with_the_colours_of_its_icc_profile` in
`crates/seizurecheck-cli/tests/reports.rs` checks the colours and the notes of the report for both
profiles in a lossless WebP, a lossy WebP and both box types of an AVIF. The test beside it checks that a
linear profile, two profiles and a misplaced one get no verdict. The tests in
`crates/seizurecheck-decode/src/icc.rs`, `webp.rs` and `mp4.rs` beside it check the conflicts, the names, damaged
profiles, and which profile of a file counts.

## Pros and Cons of the Options

### Recognise the profiles that a PNG may have

Compare the digest of the whole profile with the two that ADR 0424 lists.

* Good, because a name cannot mislead.
* Bad, because only two encodings of two colour spaces get a verdict.

### Refuse every file with a profile

A file with a profile would get no verdict, whatever the profile says.

* Good, because no profile is misread.
* Bad, because files with a plain sRGB profile would lose the verdict they can have.

### Read the curves and primaries out of any profile

seizurecheck would interpret the tags of the profile, as a colour management library does.

* Good, because most files with a profile would get a verdict.
* Bad, because a profile can hold tables and a curve for each channel that no measurement of seizurecheck
  covers. That is a change for all image formats together.
