# NHK and JBA guideline, 2020 revision

「アニメーション等の映像手法に関するガイドライン」 (guideline on animation and similar visual techniques), published jointly
by NHK (日本放送協会) and the Japan Commercial Broadcasters Association (JBA, 日本民間放送連盟) under the heading
「アニメーション等の映像手法について」. Created 1998-04-08 after the 1997 incident with an animated programme, revised
2006-04-01 (after ITU-R BT.1702 of 2005) and 2020-04-01 (after BT.1702-2 of 2019, adding a reading
for HDR video).

- Where to get it: free, in Japanese, on the JBA site at
  [j-ba.or.jp/stance/jba103852.html](https://j-ba.or.jp/stance/jba103852.html). The address cited in
  the Trace paper now returns 404; an [April 2025 archive
  copy](https://web.archive.org/web/20250403040424/https://j-ba.or.jp/category/broadcasting/jba103852)
  of the old address has the same text. The 2006 text is in a [cable operator's programme
  standard](https://www.tcnet.ne.jp/wp-content/uploads/community_ch/broadcasting-plan-standard/standard_Exhibit.pdf).
- Currency check on 2026-11-13, asked for by martinfrancois: the live page and the April 2025
  archive copy match character for character after whitespace is removed (2,310 characters each); a
  search for revisions from 2023 to 2026 found none, and broadcasters' programme standards still
  cite the 2020 revision. Not checked: NHK's own copy (nhk.or.jp blocked downloads).
- The translations below are ours. Japanese quotes are short extracts from the free JBA text.
- Harding FPA's Japan mode is "Japan NAB 2006", the text without the HDR reading.

## Rule 1: flashing

「映像や光の点滅は、原則として１秒間に３回を超える使用を避ける」: in principle, avoid flashing of images or light more than 3 times
per second, and observe:

- (1) 「「鮮やかな赤色」の点滅は特に慎重に扱う」: treat flashing of "vivid red" with particular care. No definition.
- (2) The criterion for flashing to avoid: the area flashing at the same time 「画面の１/４を超え」 (exceeds
  1/4 of the screen) and the luminance change is 「10パーセント以上」 (10% or more).
- (3) 「前項(1)の条件を満たした上で」 (having met the condition of item (1)), when the criterion in (2) is
  exceeded: at most 5 flashes per second, luminance change kept to 20% or less, and never for more
  than 2 seconds in a row (「連続して２秒を超える使用は行わない」).

HDR reading, for HDR video 「200cd/m2超の高輝度領域を含む」 (containing bright regions above 200 cd/m2):

- (2) The criterion: flashing area over 1/4 of the screen, and either ① the dark part of the flash
  「160cd/m2未満」 (below 160 cd/m2) with a change 「20cd/m2以上」 (20 cd/m2 or more), or ② the dark part
  「160cd/m2以上」 (160 cd/m2 or more) with a change 「点滅暗部の１/８を超える」 (more than 1/8 of the dark part).
- (3) Above that criterion: at most 5 per second, change kept to ① 40 cd/m2 or less when the dark
  part is below 160 cd/m2, or ② 1/4 of the dark part or less when it is 160 cd/m2 or more; never
  more than 2 seconds in a row.

## Rule 2: inversions and scene changes

「コントラストの強い画面の反転や、画面の輝度変化が20パーセントを超える急激な場面転換は、原則として１秒間に３回を超えて使用しない」: in principle, do not use
strong-contrast screen inversions, or abrupt scene changes whose screen luminance change exceeds
20%, more than 3 times per second.

HDR reading: abrupt scene changes where ① the dark part is below 160 cd/m2 and the screen luminance
change exceeds 40 cd/m2, or ② the dark part is 160 cd/m2 or more and the change exceeds 1/4 of the
dark part.

## Rule 3: regular patterns

「規則的なパターン模様(縞模様、渦巻き模様、同心円模様など)が、画面の大部分を占めることも避ける」: also avoid regular patterns (stripes, spirals,
concentric circles and the like) occupying most of the screen. No numbers.

## Notes and closing text

- Note 1: for measurement, nominal SDR peak level is assumed shown at 200 cd/m2; HDR peak at 1,000
  cd/m2 for HLG and 10,000 cd/m2 for PQ.
- Note 2: broadcasters apply the HDR reading as soon as their operations are ready.
- Closing paragraph: care for viewing by infants, children and young people; producers should be
  aware of streams of camera flashes, lightning, fire and volcanic eruptions; advice to viewers such
  as watching in a bright room at a distance is a useful prevention.

An NHK/JBA pass does not cover subliminal images. The three rules above do not test whether
a viewer notices a brief insert, so seizurecheck does not report one as a subliminal image.

## How it lines up with ITU-R

The HDR reading matches ITU-R BT.1702-3 Guideline 1: "more than 1/8 of the dark part" is the same as
a Michelson contrast above 1/17, because (L_max − L_min)/(L_max + L_min) > 1/17 gives 16 L_max > 18
L_min, so L_max > 1.125 L_min. The split at "160 cd/m2 or more" also matches Guideline 1's "not less
than 160". The SDR numbers line up with 200 cd/m2 peak white: 10% and 20% of 200 cd/m2 are the 20
and 40 cd/m2 of the HDR reading. That last point is an observation, not something the text states.

## What the text leaves undefined

| Gap | Where seizurecheck settles it |
| --- | --- |
| "Vivid red" | [ADR 0016](../adr/0016-iso-red-flash-definition-for-broadcast-standards.md): the ISO definition, failing on the 1/4-screen area and 3-per-second count, with no relaxed 5-per-second tier for red |
| 10% and 20% "of what" in the SDR rules (peak white, the darker level, or signal level) | [ADR 0050](../adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md): shares of the 200 cd/m2 peak, so 20 and 40 cd/m2, the numbers of the guideline's own HDR reading. Harding's reading for Rule 2 uses 20 IRE, a signal-level unit |
| How rule 1 (1) affects the relaxed tier in rule 1 (3) | [ADR 0050](../adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md) and [ADR 0407](../adr/0407-vivid-red-inside-the-flash-area-refuses-the-nhk-jba-relaxed-tier.md): the relaxed tier never applies to red flashes ([ADR 0016](../adr/0016-iso-red-flash-definition-for-broadcast-standards.md)) and is also refused if a pixel in the luminance flash area has even one sampled or gradual red transition under either red test in the same one-second window |
| How the three-flash limit and the relaxed tier combine | [ADR 0050](../adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md): more than 3 luminance flashes a second over more than a quarter of the frame fail unless the tier applies and its count, strength and duration limits all hold. A flash that moves across the picture is held to the same limits ([ADR 0600](../adr/0600-a-flash-that-moves-uses-the-relaxed-tier-only-within-all-its-limits.md)) |
| Abrupt scene change and "strong-contrast inversion" | Step 1 of the four-step procedure points to Harding's published reading: 80% of the image with a 20 IRE transition, which lowers the allowed transitions from 6 to 3 ([flash measurement details](../research/flash-measurement-details.md)). [ADR 0050](../adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md) keeps the 80% and the limit of 3, with the guideline's own change of more than 40 cd/m2 in place of 20 IRE. [ADR 0338](../adr/0338-a-scene-change-continues-the-one-before-only-in-one-direction.md): scene changes merge into one only while at least 80% of the frame goes the same way in each, so an inversion, in which parts of the picture go opposite ways, counts every time. [ADR 0530](../adr/0530-an-inversion-counts-however-long-it-takes.md): a scene change is abrupt when it is made within 66 ms, and an inversion that undoes the change before it counts however long it takes |
| "Most of the screen" for patterns | [ADR 0093](../adr/0093-four-rule-sets-judge-regular-patterns-with-itu-r-numbers-for-nhk-jba.md): ITU-R's numbers by step 1a of the four-step procedure, more than 40% of the frame for a stationary pattern and more than 25% for a changing one, with more than five stripe pairs. NHK's 1998 detector failed a frame when periodic blocks covered more than 30% of the screen, a value its authors call in-house and empirical ([pattern hazards](../research/pattern-hazards.md)); a tool maker's number comes after a standard's |
| Contrast, duration and motion of a pattern | The [pattern model](../architecture/pattern-model.md): NHK/JBA's own flash critical difference ([ADR 0094](../adr/0094-stripes-count-when-they-differ-by-the-flash-critical-difference.md)), 0.5 s or longer ([ADR 0098](../adr/0098-a-pattern-counts-once-it-has-been-on-screen-for-half-a-second.md)), and ITU-R's motion classes ([ADR 0100](../adr/0100-pattern-motion-classes-from-polarity-flips.md)) |
| How a transition and simultaneous area are measured | [ADR 0325](../adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md): per pixel, within 66 ms and between turning points, however long a change takes, each counted apart; [ADR 0157](../adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md) and [ADR 0045](../adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md); the whole model is in the [analysis model](../architecture/analysis-model.md) |
| When a file counts as HDR "containing bright regions above 200 cd/m2" | [ADR 0211](../adr/0211-nhk-jba-holds-pq-and-hlg-content-up-to-200-cd-m2-to-the-sdr-numbers.md): a file with a PQ or HLG transfer function and one pixel above 200 cd/m2 in any frame analysed; one that stays at or below gets the numbers for SDR content |
| No published test videos are known for this guideline | seizurecheck generates its own threshold tests ([ADR 0256](../adr/0256-evidence-backed-reference-acceptance.md)) |
| In which primaries the red share is read, which decides whether the same light is a saturated red in a BT.709 file and in a wide-gamut one | [ADR 0334](../adr/0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md): a share of 0.8 or more in the content's own primaries or in BT.709 primaries, and the red rule read under each of the two tests apart |
