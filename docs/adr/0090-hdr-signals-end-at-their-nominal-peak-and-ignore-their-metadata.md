---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# HDR signals end at their nominal peak and ignore their metadata

Narrowed by [ADR 0278](0278-cinema-white-p3-keeps-independent-colour-tags.md): cinema-white P3 retains native-white PQ scaling and existing SDR assumptions, while its HLG analysis is refused.

Narrowed by [ADR 0279](0279-bt2020-constant-luminance-keeps-its-reconstruction-curve.md): matrix 10 with the shared SDR reconstruction curve is accepted with negative flooring and positive headroom; the HDR clipping and metadata decisions remain unchanged.

Narrowed by [ADR 0342](0342-a-dolby-vision-video-whose-base-layer-is-compatible-with-nothing-gets-no-verdict.md): a video whose Dolby Vision configuration states a base layer compatible with nothing, profile 5 or no base layer in the stream gets no verdict.

Narrowed by [ADR 0423](0423-hevc-frame-metadata-can-identify-dolby-vision-profile-5.md).
For HEVC without a configuration, a decoded Dolby Vision header indicating profile 5
or an unreadable header also ends the check without a verdict.

## Context and Problem Statement

[ADR 0042](0042-photometric-model-per-standard-and-content-type.md) measures PQ content at the
absolute luminance the PQ curve codes, up to 10,000 cd/m2, and HLG content on a display with its
peak at 1,000 cd/m2 and a system gamma of 1.2. Those are the screens of ITU-R BT.1702-3 Annex 2
Table 1. Four points that decide a luminance are still open:

* A narrow-range signal has code values above nominal peak: 941 to 1,023 at 10 bit. The analysis
  model keeps SDR levels above 1 up to the highest code. The PQ curve of ITU-R BT.2100 Table 4 is
  defined for levels from 0 to 1 only, and the HLG curve of Table 5 gives a scene light above 1
  there, more than the display's peak.
* An HDR file can carry the mastering display's colour volume (SMPTE ST 2086) and the content
  light levels MaxCLL and MaxFALL (CTA-861.3). A player can tone map with them.
* Under HLG the light of one component depends on the luminance of the whole pixel, so one table
  per component, as for every other model, can't give it.
* HDR content is often mastered in the P3 primaries with the D65 white.
  [ITU-R BT.2100-3, Tables 6 and 7](https://www.itu.int/dms_pubrec/itu-r/rec/bt/R-REC-BT.2100-3-202502-I!!PDF-E.pdf)
  defines non-constant-luminance Y'CbCr and ICtCp as distinct signal representations.

## Decision Drivers

* The same file must get the same verdict on every platform: integers after the lookup tables
  ([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md)).
* No digest of an SDR table or an SDR result may move.
* A verdict must not depend on how one player maps HDR to one screen.
* The display a text names decides the light, before any reading of our own
  ([ADR 0015](0015-four-step-procedure-for-interpretations.md)).

## Considered Options

* Levels end at 1, metadata is ignored, HLG through a second table of scene luminance
* Levels above 1 follow the curves on, metadata is ignored
* The mastering peak from the metadata replaces the nominal peak

## Decision Outcome

Chosen option: "Levels end at 1, metadata is ignored, HLG through a second table of scene
luminance", because it measures every file on the screens BT.1702-3 names, whose peaks are
10,000 and 1,000 cd/m2, stays inside the domains of the two curves, and needs no floating point
after the tables.

* A PQ or HLG signal level above 1 is taken as 1. A code value above nominal peak shows as nominal
  peak: 10,000 cd/m2 under PQ, 1,000 cd/m2 under HLG. A level below black is black, as for SDR.
  SDR levels above 1 stay as the analysis model says.
* Mastering-display and content-light-level metadata change nothing. Nothing is tone mapped. The
  ITU-R screens are the display every rule set measures HDR content on.
* The HLG table holds scene light per component in units of 2^-24 of nominal peak, ended at 1:
  BT.2100's rounded constants give 1.000 000 03 at level 1. The weighted sum of the three, with the
  luminance weights of the content's primaries, is the scene luminance `Ys`. A second table of
  65,537 entries holds `1,000 cd/m2 * (i / 65,536) ^ 1.2` in units of 1/65,536 cd/m2, and the
  display luminance of a pixel is the line between the two entries around `Ys / 256`, rounded half
  up. The red share and the chromaticity come from the scene light, because the system gamma
  scales the three components by one factor and both are ratios.
* P3 with the D65 white (SMPTE EG 432-1) is a set of primaries of its own. No standard prints its
  luminance weights, so they come from the middle row of its integer matrix: 15,006, 45,334 and
  5,196 units. P3 with the white of digital cinema is not supported.
* Constant-luminance Y'CbCr and ICtCp have no matrix in the colour description, so a decoder
  refuses them before the analysis sees a frame.

Deciding steps of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): step
1a for the levels above 1 and for the metadata. BT.1702-3 Annex 2 names the peak of each screen,
10,000 cd/m2 for PQ and 1,000 for HLG, and a screen with that peak can't show more. No text that
seizurecheck checks names a mastering display or a tone mapping.

### Consequences

* Good, because every PQ and HLG table holds BT.2100's own curve, and a test pins the SHA3-256
  digest of each table at every bit depth from 8 to 16, both ranges, and of the system gamma table.
* Good, because the luminance stays in 32 bits: 10,000 cd/m2 is 655,360,000 units, below the
  widened limit of 2^30.
* Good, because the HLG luminance is integer arithmetic after two lookups. The line between two
  entries is within 8 units of 1/65,536 cd/m2 of the curve, and within 1.01 units above
  1 cd/m2.
* Bad, because a change between two code values above nominal peak, 941 and 1,000 at 10 bit for
  example, has no transition, where the curves followed on would give one. Mastered content rarely
  uses these codes, and a change between one of them and a level below peak still counts.
* Bad, because a player that tone maps a 4,000 cd/m2 master to a 1,000 cd/m2 screen shows less
  light than the verdict measured. The verdict errs to the strict side there.
* Neutral, because SDR levels above 1 still follow their curves, as the analysis model has it, so
  SDR and HDR treat super-white apart. Changing SDR would move SDR results.
* Bad, because a PQ file without tags is read as SDR video and gets a verdict about the wrong
  luminance. The result names the photometric model and the colour description it used.
* Neutral, because HLG costs one table of 256 KiB per analysis and one more lookup per pixel.

### Confirmation

`crates/seizurecheck-core/tests/photometry_hdr.rs` holds the luminance of the code values on both sides
of 20 and 160 cd/m2 at 10 and 12 bit, narrow and full range, for PQ and HLG, worked out apart from
the code in 60-digit decimal arithmetic. It also holds the light of code values above nominal
peak, the primaries of BT.2020 and P3, and the system gamma table.
`crates/seizurecheck-core/tests/photometry_tables.rs` pins the digest of every table.
`crates/seizurecheck-core/tests/flash/hdr.rs` holds whole videos on both sides of every HDR limit.

## Pros and Cons of the Options

### Levels end at 1, metadata is ignored, HLG through a second table of scene luminance

PQ and HLG signal levels above 1 are taken as 1, the HDR metadata changes nothing, and HLG adds
the system gamma per pixel through a table indexed by scene luminance.

* Good, because both curves are used only where BT.2100 defines them.
* Good, because the verdict depends on the file and the rule set only.
* Neutral, because narrow-range code values above 940 are rare in mastered content.

### Levels above 1 follow the curves on, metadata is ignored

The analysis model's rule for SDR, kept for HDR.

* Good, because SDR and HDR read levels the same way.
* Good, because a change between two code values above nominal peak counts.
* Bad, because PQ above level 1 gives up to about 25,200 cd/m2 at 10-bit code 1,023, which no
  reference display shows, and HLG gives scene light above the peak the system gamma table covers.
* Bad, because the tables would need 64 bits per entry for the same headroom.

### The mastering peak from the metadata replaces the nominal peak

A PQ file mastered on a 1,000 cd/m2 display is measured as if code values above 1,000 cd/m2 showed
1,000.

* Good, because it is closer to some consumer screens.
* Bad, because the result then depends on metadata that is often missing or wrong, and on a tone
  mapping no text defines.
* Bad, because BT.1702-3 measures HDR on the reference display, not on the mastering display.

## More Information

The PQ constants of BT.2100 Table 4 are fractions over powers of two, so each is exact in binary:
`m1 = 2610 / 16384`, `m2 = 2523 / 4096 * 128`, `c1 = 3424 / 4096`, `c2 = 2413 / 4096 * 32` and
`c3 = 2392 / 4096 * 32`. The HLG constant `a = 0.17883277` is the decimal BT.2100 prints, with
`b = 1 - 4a` and `c = 0.5 - a ln(4a)`. The models agree with the notes to Fig. 3 of BT.1702-3
Annex 2: PQ code 377 gives 20.07 cd/m2 and 552 gives 161.75, HLG code 362 gives 20.12 and 687
gives 160.66, the first code values at or above 20 and 160 cd/m2 that the notes name.
