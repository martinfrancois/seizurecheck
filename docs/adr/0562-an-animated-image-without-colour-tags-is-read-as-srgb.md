---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An animated image without colour tags is read as sRGB

## Context and Problem Statement

[ADR 0042](0042-photometric-model-per-standard-and-content-type.md) and
[ADR 0075](0075-colour-tags-are-taken-as-stated-or-refused-by-name.md) fill in missing colour tags by
the samples: Y'CbCr as SDR video, R'G'B' as sRGB. An animated lossy WebP stores Y'CbCr, and so does
an animated AVIF, so both were measured as television. For television ITU-R, NHK/JBA, WCAG and Trace
use the BT.1886 curve, on which dark greys are darker than on the sRGB curve, and Ofcom and ISO 9241-391
the table of Ofcom, on which they are lighter. A grey at 0.361 of the range is 17.3 cd/m2 on BT.1886,
21.4 cd/m2 on sRGB and 23.5 cd/m2 in the table, against a limit of 20 cd/m2. So a flash between black and
that grey passed four of the six rule sets in a lossy WebP and failed them in its lossless twin
([issue 885](https://github.com/martinfrancois/seizurecheck/issues/885)). Which colours does an animated
image get that states none?

## Decision Drivers

* The verdict is about what a viewer sees, and an animated image is seen in a browser or an app that
  reads it by the rules for images.
* How a file stores its samples says nothing about the screen its maker looked at.
* A tag the file states stays as it is (ADR 0075). An ICC profile states colours too
  ([ADR 0611](0611-an-animated-webp-or-avif-with-an-icc-profile-is-measured-with-its-colours.md)).

## Considered Options

* Read every animated image without colour tags as sRGB
* Read a WebP as sRGB and an AVIF as television
* Keep the rule by the samples

## Decision Outcome

Chosen option: "Read every animated image without colour tags as sRGB", because the texts that cover
these formats point there:

* The [WebP container specification](https://developers.google.com/speed/webp/docs/riff_container)
  says of the chunk for the colour profile that sRGB should be assumed without it.
* AVIF builds on MIAF. ISO/IEC 23000-22:2019 with Amendment 2, 7.3.6.4, gives a coded image without a
  colour property the primaries of BT.709, the sRGB transfer function, the BT.601 matrix and the full
  range. An AVIF can also state that its colours are unspecified, which the clause does not cover.
  Chromium cites it in
  [avif_image_decoder.cc](https://chromium.googlesource.com/chromium/src/+/main/third_party/blink/renderer/platform/image-decoders/avif/avif_image_decoder.cc)
  and takes the same values for each code that is unspecified, as its own reading.
* [CSS Color 4](https://www.w3.org/TR/css-color-4/#untagged) has browsers treat an image without a
  colour profile as sRGB, and exempts video. It is the source for GIF and APNG.

An animated image is a file that the decoder reads as one: a GIF, an APNG, an animated WebP or an AVIF
image sequence. Each property it leaves out is filled in like this, at every height:

| Property | Value |
| --- | --- |
| Primaries | BT.709, which sRGB shares |
| Transfer function | sRGB |
| Matrix of Y'CbCr | BT.601 |
| Range | full |

FFmpeg gives the pictures of a lossy WebP the BT.601 matrix and the narrow range, which are those of
the VP8 data in it, and an AV1 stream always states its range. So for these two the change is in the
primaries and the transfer function, and in the matrix of an AVIF of more than 576 lines. A GIF and
an APNG store R'G'B' and got these values before.

A matrix of FCC or YCgCo without primaries is refused in an image as in a video
([ADR 0260](0260-fcc-is-an-independent-matrix-with-stated-primaries.md),
[ADR 0275](0275-ycgco-uses-its-equal-depth-integer-inverse.md)).

The report lists the filled-in properties as an interpretation, as before, and says that the rule for
animated images gave them.

Deciding step of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): step 1c,
as for the other files without tags.

### Consequences

* Good, because an animated image gets the same verdict whether it was saved with or without loss.
* Good, because the measured light is what a browser shows.
* Bad, because an AVIF that a tool made from a television video, without passing the tags on, is
  measured as sRGB. A browser shows it that way too.
* Neutral, because the change goes both ways, and a flash that failed can pass where a browser shows less
  light than was measured before. For flashes between black and a grey, and between a grey and white, these
  pairs of states now reach, or no longer reach, the least change that counts as part of a flash:

  | Rule sets | Counts now | No longer counts |
  | --- | --- | --- |
  | ITU-R, WCAG | black and 0.35 to 0.38 of the range | 0.907 to 0.911 and white |
  | Trace | black and 0.35 to 0.38 | 0.950 to 0.952 and white |
  | NHK/JBA | black and 0.35 to 0.38 | 0.955 to 0.957 and white |
  | Ofcom, ISO 9241-391 | 0.901 to 0.906 and white | black and 0.334 to 0.349 |

  From a darker state of 160 cd/m2 on, Trace counts a contrast of 1/17 or more. NHK/JBA has no limit for
  the darker state of SDR video, so only the change counts there. Its rule on scene changes and its relaxed
  tier compare the change with 40 cd/m2 instead: black and 0.485 to 0.511 of the range now exceed that,
  and 0.907 to 0.911 and white no longer do.
  Ofcom and ISO 9241-391 already measure an animated image of R'G'B', such as a lossless WebP, on the
  sRGB curve.
* Neutral, because an AVIF whose container states colours that its AV1 header leaves out is compared with
  the filled-in ones, which are now those of an image. It is refused where the two differ
  ([ADR 0440](0440-a-container-and-a-stream-that-describe-the-colours-differently-get-no-verdict.md)).
* Neutral, because the analysis version of every rule set goes up
  ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)).
* Neutral, because a single picture gets no verdict, so the rule by the samples stays for it.

### Confirmation

`an_untagged_image_is_srgb_at_any_height_and_stated_tags_stay` in
`crates/seizurecheck-decode/src/colour.rs` checks the four values on both sides of 576 lines.
`an_animated_image_without_colour_tags_is_measured_as_srgb` in
`crates/seizurecheck-cli/tests/cli.rs` checks that a lossy WebP, its lossless twin and an AVIF fail
all six rule sets for a flash between black and a grey at 0.361 of the range, which only Ofcom and ISO
9241-391 counted as television, and that an AVIF passes all six for a grey at 0.345, which those two
counted.

## Pros and Cons of the Options

### Read every animated image without colour tags as sRGB

The container decides, whatever codec holds the pictures.

* Good, because one rule covers all formats, and each has a source.
* Bad, because the same video saved as an MP4 without tags and as an AVIF gets other luminances.

### Read a WebP as sRGB and an AVIF as television

An AVIF without colour tags would keep the reading of an AV1 video.

* Good, because an AVIF sequence is made by the tools that make video, often from one.
* Bad, because MIAF and the browsers say otherwise.

### Keep the rule by the samples

R'G'B' would stay sRGB and Y'CbCr television, in an animated image as in a video.

* Good, because nothing changes.
* Bad, because a flash that a viewer sees in a browser can pass.
