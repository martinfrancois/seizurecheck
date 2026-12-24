---
status: accepted
date: 2026-12-19
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois]
---

# PNG ICC profiles are recognised by their contents

Narrowed by [ADR 0618](0618-an-icc-profile-is-recognised-by-its-primaries-and-curves.md):
other bytes with the same colours are recognised too.

## Context and Problem Statement

FFmpeg 9.0.3 gives the decoder the decompressed profile of a PNG in frame side data.
It gives no primaries or transfer function for the profile. A Display P3 animation
then gets BT.709 primaries and the report says it lacks colour tags
([issue 435, embedded ICC profiles](https://github.com/martinfrancois/seizurecheck/issues/435)).
An animated PNG can also lose its profile after its first picture
([issue 424, colour changes at the second frame](https://github.com/martinfrancois/seizurecheck/issues/424)).

[PNG Third Edition, sections 4.3 and 11.3.2.3](https://www.w3.org/TR/png-3/#11iCCP)
lets a writer choose the profile name. It gives a usable `cICP` chunk priority over
`iCCP`, and `iCCP` priority over `sRGB` and `gAMA`. How does seizurecheck decide
which primaries and curve the profile states?

## Decision Drivers

* A file with an embedded profile states its colours even when FFmpeg gives no tags.
* The core already measures sRGB and Display P3 with the sRGB curve.
* An unknown curve must never get a verdict using the defaults for an untagged file.

## Considered Options

* Recognise two complete profiles
* Refuse every embedded profile
* Interpret the ICC tags

## Decision Outcome

Chosen option: "Recognise two complete profiles", because the two profiles match
colour descriptions the core measures and a file can give any other profile the
same name.

For an RGB or indexed PNG with an effective `iCCP` chunk, check the length and
SHA3-256 of the full decompressed profile. The [test data](../../crates/seizurecheck-cli/tests/support/icc/README.md)
pin the source and both digests. Compact ICC Profiles `sRGB-v4.icc` uses BT.709
primaries and `DisplayP3-v4.icc` uses P3-D65. Both use the sRGB curve and full range.
Keep those tags for every frame of an animated PNG. A usable `cICP` chunk still
comes first, as in FFmpeg's `populate_avctx_color_fields` in `libavcodec/pngdec.c`.

Check the colour chunks before the picture data even when the PNG has no
embedded profile. Refuse a second `cICP` chunk. FFmpeg keeps the last one. Require
exactly four bytes, matrix 0 and range 0 or 1. FFmpeg reads a missing byte as
zero, ignores extra bytes and warns about a nonzero matrix while returning RGB.
A three-byte description would give every frame a narrow range the file never
stated.

Check that the PNG states at most one `sRGB` chunk with one rendering intent
byte from 0 to 3. FFmpeg uses the sRGB curve even for an empty chunk, which
would override the gamma that the file states.

An animation can supply a separate default picture before its first frame.
FFmpeg still reads colour chunks between them. A later profile can replace the
bytes that go with the name in the header. Refuse an `iCCP`, `cICP` or `sRGB`
chunk there before applying the first frame's tags to the animation.

When a `cICP` chunk leaves the primaries, transfer function or range unspecified,
FFmpeg still omits the ICC profile from the frame. Refuse the file and explain
why the decoder cannot read the named profile.

Refuse more than one `iCCP` chunk before the picture data. FFmpeg's
`decode_iccp_chunk` replaces the previous profile each time. Checking only the
last profile would leave the first unchecked.

Raise the analysis version of all six rule sets under
[ADR 0032](0032-tool-version-and-analysis-version-per-standard.md). A Display P3 PNG
without other colour tags previously got BT.709 primaries. The change to P3 alters
the measured luminance and can change a verdict.

### Consequences

* Good, because the report identifies stated colours and does not claim it filled them in.
* Bad, because even another encoding of the same profile needs verification before
  seizurecheck will read it.

### Confirmation

In `crates/seizurecheck-cli/tests/reports.rs`, the tests with `icc_profile` in their
names cover a still PNG and an animation. All three real profiles have the same
PNG name. The linear scRGB profile and a one-byte placeholder get no verdict.
The tests beside them cover an sRGB profile with `gAMA` values 45,455 and 55,556.

The green flash test alternates black and RGB (0, 105, 0) ten times a second.
At a white level of 200 cd/m², the green measures about 20.2 cd/m² in sRGB and
19.5 cd/m² in Display P3. All six rule sets fail the sRGB file and pass the P3 file.

## Pros and Cons of the Options

### Recognise two complete profiles

Match the decompressed bytes against the two known digests. Use the name only to
explain a refusal.

* Good, because renaming or recompressing a profile leaves its meaning intact.
* Bad, because even an edit to the profile's description changes its digest.

### Refuse every embedded profile

End the check whenever an embedded profile determines the colours.

* Good, because an unknown curve never gets a verdict.
* Bad, because the sRGB animation in issue 424 would still get no verdict.

### Interpret the ICC tags

Read the colour transformations and decide whether the core can represent them.

* Good, because equivalent profiles from more encoders could get verdicts.
* Bad, because checking the primaries alone misses different channel curves and
  profiles with colour lookup tables need a separate interpretation.
