---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Transparent pictures are put on a white backdrop

Narrowed by
[ADR 0331](0331-a-video-whose-transparency-is-a-second-coded-picture-is-not-read.md): a video
whose opacity is a second coded picture beside each frame, as VP8 and VP9 store it in WebM, is
refused, because FFmpeg's decoders leave that picture out and no backdrop can be applied.

## Context and Problem Statement

GIF, APNG, animated WebP, AVIF and some video codecs store an opacity for each pixel. A viewer
never sees a transparent pixel as such: a web page or a player shows what lies behind it. The
frame of the analysis core has no alpha, and the luminance of a pixel that is half opaque depends
on the backdrop. What does the decoder hand to the analysis for a picture with transparency?

## Decision Drivers

* The analysis needs one definite code value per sample.
* Most animated images are shown on web pages, and most pages are light.
* The result must be the same on every platform, so the mixing uses integers.
* A report must be able to say that a backdrop was used.

## Considered Options

* Mix with a white backdrop by default, with black as an option
* Mix with a black backdrop by default
* Drop the opacity and analyse the stored colours
* Refuse pictures with transparency
* Analyse on white and on black and report the worse result

## Decision Outcome

Chosen option: "Mix with a white backdrop by default, with black as an option", because white is
what a transparent image most often sits on, and a user who knows the page is dark can ask for
black.

* Each sample is mixed in code values: the sample times its opacity, plus the backdrop times the
  rest, divided by the highest opacity and rounded to the nearest whole number. That is what a
  browser does when it draws an image over a page colour.
* The backdrop is white or black at the level the range of the frame gives it: the highest and
  lowest code value for full range, the nominal white and black for narrow range, and neutral
  chroma.
* A chroma sample that covers several pixels is mixed with the rounded mean of their opacities.
* Opacity that is already multiplied into the colours is refused, because the stored colours
  cannot be recovered exactly.
* `Notes::transparent_frames` counts the frames that had a pixel below full opacity, so a report
  can state the backdrop as an interpretation.

### Consequences

* Good, because an opaque picture stored with an alpha channel decodes to exactly its colours.
* Good, because a flash between a transparent and a dark frame is measured as a viewer on a
  light page sees it.
* Bad, because the same image on a dark page can flash where it does not on white, and the
  default run does not see that. The report must name the backdrop.
* Bad, because mixing in code values is not mixing in light. It matches browsers, not physics.

### Confirmation

`transparent_pixels_show_the_backdrop`,
`a_narrow_range_backdrop_is_video_white_or_video_black_without_colour` and
`frames_with_transparent_pixels_are_counted` in `crates/seizurecheck-decode/tests/decode/images.rs`,
and `a_sample_over_a_backdrop_is_mixed_by_its_opacity_and_rounded` with its neighbours in
`src/picture.rs`.

## Pros and Cons of the Options

### Mix with a white backdrop by default, with black as an option

`Options::backdrop` chooses white or black, and white is the default.

* Good, because one run gives one verdict for the most common way the image is shown.
* Bad, because the other backdrop needs a second run.

### Mix with a black backdrop by default

The same mixing, with black unless white is asked for.

* Good, because it fits video players and dark pages.
* Bad, because animated images, where transparency is common, are mostly shown on light pages.

### Drop the opacity and analyse the stored colours

The colour channels would be taken as they are.

* Good, because nothing is mixed.
* Bad, because the colour stored under a fully transparent pixel is arbitrary, often black, and
  would be analysed as if it were shown.

### Refuse pictures with transparency

Any frame with an alpha channel would be an error.

* Good, because no backdrop has to be chosen.
* Bad, because many animated GIF and WebP images use transparency, and they are in scope
  ([ADR 0026](0026-version-1-scope-files-in-verdicts-out.md)).

### Analyse on white and on black and report the worse result

Every transparent image would be decoded and analysed twice.

* Good, because neither backdrop would be missed.
* Bad, because it doubles the work and gives a verdict for a page that may not exist. The command
  can offer it later by running twice with the option.
