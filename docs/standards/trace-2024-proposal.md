# Trace Center 2024 proposal

"Proposed Photosensitive Epilepsy Hazard guidance" by J. Bern Jordan and Gregg C. Vanderheiden,
Trace Center, University of Maryland, 2024. It is a research proposal, not a standard; seizurecheck
labels its verdict as a verdict against a proposal ([ADR 0009](../adr/0009-six-rule-sets-in-version-1.md)). The text
extends the existing guidelines to phones, large screens, HDR and high frame rates, and marks two
of its values as working values: the 66 ms of the qualifying duration and the 20 ms of sufficiently
synchronized.

- Where to get it: [traceRERC/pseGuidelines](https://github.com/traceRERC/pseGuidelines).
  `pseGuidelines.md` is the proposal (CC BY 4.0). `guidelinesFromPaper.md` is the original text from
  the paper (CC BY-ND 4.0). The repository was created on 2024-01-24.
- Version: read at commit 48d0c20 of 2024-12-17, the text that the repository's
  [changelog](https://github.com/traceRERC/pseGuidelines/blob/4e22e40e8602c8081dc21796eff5dba5d0748fc5/CHANGELOG.md)
  calls 1.0.0. Version 1.0.1 of 2026-12-17, at commit 4e22e40, changes wording only. It states no
  other number or condition, and says in plainer words that the red share is taken from linear
  channel values, as seizurecheck does (compared on 2026-12-23).
- Basis: Jordan and Vanderheiden, "International Guidelines for Photosensitive Epilepsy: Gap
  Analysis and Recommendations", ACM Transactions on Accessible Computing 17 (2024), [doi
  10.1145/3694790](https://doi.org/10.1145/3694790), author manuscript
  [PMC11872230](https://pmc.ncbi.nlm.nih.gov/articles/PMC11872230/). The paper contradicts itself in
  eight places ([sources](../research/sources.md)), so rule logic comes from `pseGuidelines.md` and
  from Trace's test definitions, not from the paper's tables.
- Read on 2026-11-13. Quotes below are from `pseGuidelines.md` (CC BY 4.0).

## The provision (normative in the proposal)

There is no one-second span with "more than 6" luminance transition counts or red transition counts
where the transitions:

1. alternate in direction;
2. "equal or exceed the critical transition difference";
3. are of qualifying duration; and
4. have a summed area, including adjoining or nearby areas that are sufficiently synchronized to be
   treated as one transition, that is "equal to or greater than the potentially hazardous area
   threshold".

More than 6 transitions is more than three flashes.

## Definitions

- Counts: luminance and red transitions "are counted separately". One transition can count as both.
  Fast flashes are counted differently.
- Red transition: between a saturated red state and a different colour state whose difference equals
  or exceeds the critical transition difference, in either direction, "regardless of luminance". The
  colours in a sequence need not match each other.
- Fast flashes: a sequence where every transition in the same direction is "separated by 15 ms or
  less". All same-direction transitions in it merge into one, so the sequence counts as two
  transitions. The merged flash is analysed at the start of the sequence and, in a separate
  analysis, at its end. A note links 65 Hz or faster to significantly reduced risk.
- Critical transition difference:
  - red: a colour difference "0.2 units or greater" on the 1976 CIE UCS diagram between a saturated
    red and a different colour;
  - luminance: if the lower state is "<80%" of the reference luminance, a difference of "10% of the
    reference luminance"; if the lower state is "≥80%", a Michelson contrast of "1/17".
- Reference luminance: sRGB, relative luminance 1.0 (IEC 61966-2-1); SDR television (BT.709 or
  BT.2020), the BT.1886 EOTF with reference and white at 200 cd/m2 and black at 0.0 cd/m2; PQ and
  HLG HDR, a reference of 200 cd/m2 with the BT.2100 transfer functions; known display hardware, the
  display's reference white. Notes: 200 cd/m2 gives 20 cd/m2 with the darker state below 160;
  theatre viewing at 48 cd/m2 gives 4.8 cd/m2 below 38.4; HDR content is assumed mastered with 200
  cd/m2 as reference white; luma Y′ "is not the same as relative luminance".
- Qualifying duration (working value): "66 ms or less". A change that takes longer to reach the
  critical difference "does not count as a flash transition".
- Potentially hazardous area threshold: a combined area that "equals or exceeds":
  - known screen size and typical viewing distance: 0.006 sr of any 10° field of view (25% of it);
  - television of unknown size: 25% of the screen;
  - screens of unknown type and size: 25% of any 416 x 416 px subarea, in CSS pixels of 0.0213°,
    analysed at the content's largest displayed size. The reference screen for this is a 23-inch
    1920 x 1080 monitor at 71.1 cm (28 in.).
  - A note says 25% of the screen for television was kept for backward compatibility, and that its
    risk is higher with modern displays and viewing distances.
- Sufficiently synchronized (working value): same direction "within 20 ms of each other"; such areas
  are added together.
- Saturated red: R/(R+G+B) ≥ 0.8, where R, G and B are "the normalized linear values … after gamma
  correction and any other transformations".

## Boundaries that differ from the other rule sets

| Point | Trace 2024 | Others |
| --- | --- | --- |
| Red difference | 0.2 or greater | ISO and WCAG: more than 0.2 |
| Area | equals or exceeds the threshold | ITU-R, Ofcom, ISO: more than 25%; WCAG: fails above 25% |
| Count | more than 6 transitions | more than three flashes |
| WCAG-style window | 416 x 416 CSS px | WCAG: 341 x 256 CSS px |

seizurecheck applies each rule set's own boundaries ([ADR 0017](../adr/0017-each-rule-set-keeps-its-own-boundaries.md)). The
416 x 416 window applies to the Trace 2024 rule set only.

## What the text leaves undefined

| Gap | Where seizurecheck settles it |
| --- | --- |
| Which of the three area cases applies to a file of unknown destination | [ADR 0049](../adr/0049-flash-area-windows-scale-with-the-frame.md): the 416 x 416 window, which Trace's own lists expect; a stated viewing condition ([ADR 0021](../adr/0021-viewing-condition-default-with-override.md)) selects the known-screen case; the television case is not applied |
| "after gamma correction" next to "linear values" for saturated red | [ADR 0048](../adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md): linear values, which Trace's own lists require. The equation's own wording says the same, as WCAG does, and version 1.0.1 words it as linear, gamma-decoded values; the Trace paper has the same conflict ([sources](../research/sources.md)) |
| How near "adjoining or nearby" areas must be in space (only the 20 ms time window is defined) | [ADR 0046](../adr/0046-trace-2024-admits-transitions-through-a-synchrony-gate.md): areas add up when they lie inside one 416 x 416 window |
| How a transition's 66 ms is measured across frames | [ADR 0194](../adr/0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md): from the first frame that shows the change, as section 6.4.1 and Figure 8 of the paper behind the proposal measure it. The earlier samples are the frames at most 66 ms old, on exact timestamps, and the frame before the oldest of them. Twelve of Trace's own videos that pass a change over two frames are listed as not met |
| Which reference luminance applies to SDR files that may play on a computer or a television | [ADR 0042](../adr/0042-photometric-model-per-standard-and-content-type.md): the file's transfer function decides, sRGB as relative luminance and BT.709 video through BT.1886 at 200 cd/m2; not discussed in the interview. A verdict on SDR video lists the interpretation `sdr-video-is-television-on-a-bt1886-display` ([ADR 0452](../adr/0452-trace-names-its-reading-of-sdr-video-as-television.md)) |
| Extended flashing | The proposal has no rule; [ADR 0035](../adr/0035-extended-flashing-is-a-warning.md) |
| Patterns | The proposal has none |
| In which primaries the red share is read, which decides whether the same light is a saturated red in a BT.709 file and in a wide-gamut one | [ADR 0334](../adr/0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md): a share of 0.8 or more in the content's own primaries or in BT.709 primaries, and the red rule read under each of the two tests apart |
