---
status: accepted
date: 2026-11-16
decision-makers: ["martinfrancois, for the numbers such content gets, by the strict reading of ADR 0015, on 2026-11-16", "implementing coding agent, for how the analysis finds them and what counts as a region"]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# NHK/JBA holds PQ and HLG content up to 200 cd/m2 to the SDR numbers

Narrowed by [ADR 0325](0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md): a time range under NHK/JBA is
analysed from the start of the file, so a pixel above 200 cd/m2 anywhere before the range brings
the reading for HDR content.

## Context and Problem Statement

The NHK/JBA guideline gives a reading for HDR video "containing bright regions above 200 cd/m2"
([the restated text](../standards/nhk-jba-2020.md)). [ADR 0050](0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md)
applied that reading to every file with a PQ or HLG transfer function, whatever its brightest
region, because an SDR signal peaks at 200 cd/m2. That shows no SDR file qualifies, not that every
PQ or HLG file does ([issue 56](https://github.com/martinfrancois/seizurecheck/issues/56)).

The two readings differ in one band. With a darker state below 160 cd/m2 both count a change of
20 cd/m2 or more as a transition. From 160 cd/m2 on, the reading for HDR content needs more than
1/8 of the darker state, 20 to 25 cd/m2 below 200 cd/m2, where the SDR numbers need 20 cd/m2. A
change between 160 and 180 cd/m2 is a transition under the SDR numbers and none under the reading
for HDR content. The strong changes of the relaxed tier and of rule 2 never differ on such
content: from a darker state of 160 cd/m2 on, a change of more than 40 cd/m2 ends above 200
cd/m2.

Which numbers does a PQ or HLG file get when no part of it goes above 200 cd/m2, and how does the
analysis know, when it learns the brightest part of a video only at its end?

## Decision Drivers

* martinfrancois decided the numbers by the strict reading of
  [ADR 0015](0015-four-step-procedure-for-interpretations.md): such a file gets the numbers for
  SDR content, under which more videos fail.
* The verdict must be the one an analysis would give that knew the brightest part from the start.
* The analysis takes one frame at a time and keeps no frames. A library caller may not be able to
  give the frames a second time.
* The cheapest way that stays exact.

## Considered Options

* Measure with both sets of numbers in one pass and keep the result the brightest pixel picks
* A first pass for the brightest pixel, and a second analysis of NHK/JBA only when it stays at
  200 cd/m2 or below
* One combined test: the reading for HDR content, plus a change of 20 cd/m2 or more while the
  brighter state is at 200 cd/m2 or below
* Keep the reading for HDR content for all PQ and HLG content

## Decision Outcome

Chosen option: "Measure with both sets of numbers in one pass and keep the result the brightest
pixel picks", because it is exact for every caller, also one that can give the frames only once,
reads every frame once, and costs work only for NHK/JBA on PQ and HLG content.

* `RuleSet::hdr_numbers_above_cd_m2` holds the level: 200 cd/m2 for NHK/JBA, the peak of SDR
  content in its note 1, and `None` for the other rule sets, whose texts set no level.
* On PQ and HLG content the analysis adds NHK/JBA twice, once with its numbers for HDR content and
  once with those for SDR content. The two share photometry and red flashes, and every other stage
  with equal limits, as any two rule sets do
  ([ADR 0054](0054-one-pass-core-with-rule-sets-as-data.md)). The numbers for SDR content add a
  detection of luminance transitions, its count, and a pattern detector with that critical
  difference.
* The photometry stage notes whether some pixel of a frame it measured went above 200 cd/m2, and
  stops looking once one did. At the end the analysis keeps the result whose numbers that picks
  and drops the other. `RuleSetResult::numbers` says which.
* Once a pixel went above 200 cd/m2, the state with the numbers for SDR content can no longer
  give the result, so it goes, with the stages only it reads. Bright content pays for the second
  numbers in its first frames only.
* One pixel above 200 cd/m2, in any frame the analysis measures, brings the reading for HDR
  content. The text names no size for a region. The brightest light of HDR content is measured
  per pixel where a standard measures it: the maximum content light level of CTA-861.3 is the
  brightest pixel of the whole video. The light comes from the pixels, as everywhere else, not
  from that metadata ([ADR 0090](0090-hdr-signals-end-at-their-nominal-peak-and-ignore-their-metadata.md)).
* With a time range, the frames measured are those of the range and its margins. A file whose
  bright frames all lie outside them gets the SDR numbers there: the strict side.
* `hdr-reading-for-pq-and-hlg-content` now names the reading for HDR content once one pixel goes
  above 200 cd/m2, and a verdict lists it when the result used those numbers.
  `percentages-are-shares-of-the-sdr-peak` is listed whenever the result used the SDR numbers, on
  SDR content and on PQ and HLG content that stays at or below 200 cd/m2.
* The analysis version of NHK/JBA rises.

### Consequences

* Good, because a PQ or HLG file that stays at or below 200 cd/m2 gets the numbers the guideline
  gives for it, and the verdict is the one a second analysis would give.
* Good, because the other rule sets and SDR content do no new work.
* Bad, because NHK/JBA on PQ and HLG content with no pixel above 200 cd/m2 runs a second
  detection, count and pattern detector to its end. With all six rule sets on a still grey of
  10-bit PQ and HLG at 1920 by 1080, a frame took 44% and 41% more processor time in the median,
  and the run a third more memory (see More Information).
* Neutral, because content with a pixel above 200 cd/m2 in its first frames pays nothing
  measurable, and SDR content no difference the measurement could tell from noise.
* Bad, because one bright pixel is enough to bring the looser numbers. A reading that asks for a
  larger region would fail more videos; it has no source to give its size.

### Confirmation

The tests in `crates/seizurecheck-core/tests/flash/nhk_jba/hdr.rs`: a change from 178.61 to 199.30
cd/m2 is a relaxed-tier flash when nothing goes above 200 cd/m2 and nothing when one pixel does,
and so is one from 173.23 to 193.49 cd/m2 on HLG content; a
change ending at 201.49 cd/m2 gets the reading for HDR content by itself; below a darker state of
160 cd/m2 both readings count 20 cd/m2; a pixel of exactly 200 cd/m2 keeps the SDR numbers and one
unit more brings the reading for HDR content; a bright pixel in the last frame decides for the
flashing before it; the interpretations a verdict lists on dim and on bright content; and the
second detection and count, present before the first frame and gone after a bright one.

## Pros and Cons of the Options

### Measure with both sets of numbers in one pass

The analysis measures NHK/JBA on PQ and HLG content with both sets of numbers and keeps the
result the brightest pixel picks at the end.

* Good, because it is exact and reads every frame once.
* Good, because stages with equal limits are shared, so the second set of numbers costs only what
  differs.
* Bad, because the work for NHK/JBA on PQ and HLG content grows.

### A first pass for the brightest pixel, then a second analysis

A first pass over the file finds the brightest pixel, and a second analysis of NHK/JBA follows
when it stays at 200 cd/m2 or below.

* Good, because no second set of stages runs.
* Good, because on a dim file it may cost less than the second set of numbers. The first pass
  decodes the whole file and measures the luminance of every pixel; decoding alone on one thread
  took 7% to 32% of a whole check of the three clips in
  [ADR 0200](0200-the-decoder-runs-on-one-thread.md).
* Bad, because a bright file is decoded twice up to its first pixel above 200 cd/m2, and a dim
  one wholly.
* Bad, because the library's caller has to give the frames twice, which a caller with a live
  source cannot.

### One combined test

The issue's stricter test: a change of 20 cd/m2 or more counts while the brighter state is at 200
cd/m2 or below, next to the reading for HDR content.

* Good, because it needs one set of stages.
* Bad, because it is exact only for dim content. On a file with a pixel above 200 cd/m2 it counts
  changes in the band that the reading for HDR content does not, so it fails such files where
  martinfrancois's decision passes them.

### Keep the reading for HDR content for all PQ and HLG content

Every PQ and HLG file keeps the reading for HDR content, as ADR 0050 decided.

* Good, because nothing changes.
* Bad, because it passes changes in the band that the guideline's numbers for such content fail,
  the side martinfrancois ruled out.

## More Information

The guideline's text is restated in `docs/standards/nhk-jba-2020.md`. Issue 56 has the band and
the example of 160 and 180 cd/m2.

### Cost

`analysis_speed` with all six rule sets on one thread, 20 frames of 1920 by 1080 a run, against
`main` in 7 alternating pairs pinned to processors 0 to 7 at plain priority, at a one-minute load
of 6 to 24 (10 to 24 for PQ and HLG). The still middle grey stays below 200 cd/m2 and keeps both sets of numbers to the end;
the flashing picture goes above it in its first frame. The time is the example's own time per
frame; the memory is the median peak.

| Content | Picture | Median time difference | Pairs, lowest to highest | Memory, main and this change |
| --- | --- | --- | --- | --- |
| PQ 10 bit | still | +44.2% | +30.7% to +65.3% | 324 and 432 MB |
| HLG 10 bit | still | +40.5% | +25.0% to +53.7% | 324 and 432 MB |
| PQ 10 bit | flashing | +3.6% | -13.3% to +12.8% | 660 and 661 MB |
| HLG 10 bit | flashing | +1.9% | -13.0% to +2.8% | 660 and 661 MB |
| sRGB | still | +3.5% | -21.6% to +20.3% | 330 and 330 MB |
| SDR video | still | +2.8% | -19.8% to +65.4% | 455 and 455 MB |

With 7 pairs the 95% confidence interval of the median by the sign test runs from the lowest to
the highest pair, so only the two still pictures of PQ and HLG are clearly slower.
