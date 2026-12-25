# WCAG Success Criterion 2.3.1

Web Content Accessibility Guidelines, Success Criterion 2.3.1 "Three Flashes or Below Threshold"
(Level A). The normative wording of the criterion is the same in WCAG 2.0, 2.1 and 2.2. The
informative note that says how to measure a red flash changed between editions. WCAG 2.0 and the
first edition of WCAG 2.1, of 5 June 2018, give the (R − G − B) x 320 formula. WCAG 2.2 and the
WCAG 2.1 editions of 21 September 2023 and 6 May 2025 give a distance on the CIE 1976 u′v′
diagram. W3C states that content conforming to WCAG 2.2 also conforms to 2.0 and 2.1.

- Where to get it: free from W3C:
  [WCAG 2.2 normative text](https://www.w3.org/TR/WCAG22/#three-flashes-or-below-threshold) and the
  [Understanding page for 2.3.1](https://www.w3.org/WAI/WCAG22/Understanding/three-flashes-or-below-threshold.html)
  (informative). The [WCAG 2.1 edition of 6 May
  2025](https://www.w3.org/TR/2025/REC-WCAG21-20250506/#dfn-general-flash-and-red-flash-thresholds)
  has the same red note as 2.2. [WCAG 2.0](https://www.w3.org/TR/WCAG20/#general-thresholddef) and
  the [WCAG 2.1 edition of 5 June
  2018](https://www.w3.org/TR/2018/REC-WCAG21-20180605/#dfn-general-flash-and-red-flash-thresholds)
  have the old red formula.
- Read on 2026-11-13 from the W3C pages, and the three WCAG 2.1 editions on 2026-12-20. Quotes are
  short extracts from the W3C text.
- seizurecheck offers one WCAG choice, labelled as covering WCAG 2.0, 2.1 and 2.2, with the edition
  "text and red flash definition of WCAG 2.2, not the WCAG 2.0 red formula"
  ([ADR 0010](../adr/0010-current-editions-only-one-wcag-choice.md)).
- Success Criterion 2.3.1 is Level A. seizurecheck does not check 2.3.2 Three Flashes (Level AAA),
  2.2.2 Pause, Stop, Hide (Level A) or 2.3.3 Animation from Interactions (Level AAA);
  [issue 393](https://github.com/martinfrancois/seizurecheck/issues/393) would add 2.3.2 as a rule set.

## The criterion and its definitions (normative)

- Success criterion: "Web pages do not contain anything that flashes more than three times in any
  one second period, or the flash is below the general flash and red flash thresholds."
- Flash: "a pair of opposing changes in relative luminance that can cause seizures in some people if
  it is large enough and in the right frequency range".
- General flash and red flash thresholds: content passes if any of these holds:
  - "there are no more than three general flashes and / or no more than three red flashes within any
    one-second period"; or
  - "the combined area of flashes occurring concurrently occupies no more than a total of .006
    steradians within any 10 degree visual field on the screen (25% of any 10 degree visual field on
    the screen) at typical viewing distance".
- General flash: "a pair of opposing changes in relative luminance of 10% or more of the maximum
  relative luminance (1.0) where the relative luminance of the darker image is below 0.80".
- Red flash: "any pair of opposing transitions involving a saturated red".
- Exception: "a fine, balanced, pattern such as white noise or an alternating checkerboard pattern
  with 'squares' smaller than 0.1 degree (of visual field at typical viewing distance) on a side"
  does not violate the thresholds.
- Relative luminance: the sRGB formula, L = 0.2126 R + 0.7152 G + 0.0722 B on linearised values
  (threshold 0.04045 since May 2021; 0.03928 before, "no practical effect").

So a video fails when it has more than three general flashes or more than three red flashes in some
one-second period, and the concurrent flashing area is more than 25% of some 10° field.

## Notes to the threshold definition (informative)

- Note 1: a 341 x 256 pixel rectangle anywhere on the screen at 1024 x 768 is "a good estimate of a
  10 degree visual field" for a 15 to 17 inch screen at 22 to 26 inches. That is 75 to 85 ppi,
  "lower, and thus more conservative than the nominal CSS pixel resolution of 96 ppi".
- Note 2: "A transition is the change in relative luminance (or relative luminance/color for red
  flashing) between adjacent peaks and valleys in a plot of relative luminance … against time."
- Note 3 (in WCAG 2.2 and in the WCAG 2.1 editions of 21 September 2023 and 6 May 2025): the
  working definition of a red flash is a pair of opposing transitions where one transition is to or
  from a state with R/(R + G + B) "greater than or equal to 0.8", and "the difference between
  states is more than 0.2 (unitless) in the CIE 1976 UCS chromaticity diagram", citing ISO
  9241-391. The Understanding page gives the u′v′ and XYZ formulas, with R, G and B "as specified
  in 'relative luminance' definition" (linear values).
- Note 4: no tool is needed when flashing is three flashes or fewer in any one second.
- The red formula of WCAG 2.0 and of the WCAG 2.1 edition of 5 June 2018, which the later editions
  replaced: in each of the two opposing transitions, one or both states have a red share of 0.8 or
  more, and (R − G − B) x 320 on linear values, with a negative value taken as 0, changes by more
  than 20. Under it two saturated reds such as #FF0000 and #FF3636 count as a red flash ([red
  flash definitions](../research/red-flash-definitions.md)). A WCAG pass from seizurecheck can be a
  red fail under this formula. [What a pass does not
  cover](../what-a-pass-does-not-cover.md#red-flashes-under-the-wcag-2-0-formula) gives two pairs
  of colours.

## Points from the Understanding page (informative)

- The 341 x 256 block becomes 341 x 256 CSS pixels, "a flashing area of 87,296 CSS pixels". A CSS
  pixel is a visual angle of about 0.0213°.
- "Content should be analyzed at the largest scale at which a user may view the content"; a video
  that can play full screen is analysed full screen.
- Content in colour spaces other than sRGB: test the version with the highest dynamic range; a
  general flash is then "a change in luminance of 20 cd/m2 or more where the darker image is below
  160 cd/m2" (citing ITU-R BT.1702), for SDR and HDR, and for HDR with the darker state at "160
  cd/m2 or more", a Michelson contrast of "1/17 or greater". That HDR boundary matches BT.1702-3
  Annex 2, not its Guideline 1 ([ITU digest](itu-r-bt-1702-3.md)).
- "For short clips that might be looped (such as GIF animations), the content should be analyzed
  while looping."
- The combined area is "calculated by adding up the contiguous area that is flashing simultaneously
  within any 10 degree angle of view".
- The specification "cannot account for the actual viewing distance that a person chooses".

## What the text leaves undefined

| Gap | Where seizurecheck settles it |
| --- | --- |
| Screen size and viewing distance for a video file | [ADR 0021](../adr/0021-viewing-condition-default-with-override.md): 341 x 256 CSS px scaled to the file at full screen on 1920 x 1080 by default, or the 10° by 7.5° rectangle of technique G176 for a known display when the user states screen size and distance ([ADR 0367](../adr/0367-wcag-gets-the-known-display-rectangle-of-technique-g176-on-a-stated-screen.md)) |
| Which boundary applies at exactly 25% of the 10° field | WCAG passes "no more than" 25%, so more than 25% fails ([ADR 0017](../adr/0017-each-rule-set-keeps-its-own-boundaries.md)) |
| "and / or" in the count condition | [ADR 0048](../adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md): luminance and red transitions are counted apart, as Trace's lists expect |
| How a transition is measured, how slow it may be | [ADR 0194](../adr/0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md): per pixel, a new extreme reached within 66 ms of the first frame that shows the change. This holds for the sampled comparison of red alone: luminance transitions run between turning points, without a limit of time ([ADR 0235](../adr/0235-wcag-luminance-transitions-follow-adjacent-extrema.md)). The whole model is in the [analysis model](../architecture/analysis-model.md), the sources in [flash measurement details](../research/flash-measurement-details.md) |
| Which colours of a gradual red change are the two states | [ADR 0291](../adr/0291-wcag-red-transitions-run-between-turning-points-of-the-red-share.md): beside the sampled comparison and the legs along one RGB component of [ADR 0280](../adr/0280-count-synchronized-single-channel-red-excursions.md), the colours at the turning points of the red share R/(R + G + B), with no limit of time, counted with and without a new start at a small reversal ([ADR 0500](../adr/0500-red-transitions-are-counted-a-second-time-without-starting-again.md)); luminance follows adjacent extrema under [ADR 0235](../adr/0235-wcag-luminance-transitions-follow-adjacent-extrema.md) |
| Whether "contiguous" requires connected areas | No: pixels inside one window add up, connected or not, as Trace's WCAG area lists expect ([ADR 0045](../adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md)) |
| How to measure the fine-pattern exception | [ADR 0055](../adr/0055-wcag-fine-balanced-patterns-by-a-block-and-balance-test.md): a block test for the size and a balance test whose limit is measured on the reference set (another approach: a low-pass filter sized to 0.1°) |
| Looping animated images | [ADR 0078](../adr/0078-animated-images-are-analysed-as-loops.md): an animated image is analysed as the loop a viewer sees, for 5 s past the end of its first pass, and every verdict lists that interpretation |
| HDR files | The Understanding page's ITU fallback, with the page's own wording "1/17 or greater" ([ADR 0042](../adr/0042-photometric-model-per-standard-and-content-type.md)); ITU-R itself says "more than 1/17" ([ADR 0052](../adr/0052-itu-r-guideline-1-wording-decides-the-hdr-flash-boundary.md)) |
| In which primaries the red share is read, which decides whether the same light is a saturated red in a BT.709 file and in a wide-gamut one | [ADR 0334](../adr/0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md): a share of 0.8 or more in the content's own primaries or in BT.709 primaries, and the red rule read under each of the two tests apart |
