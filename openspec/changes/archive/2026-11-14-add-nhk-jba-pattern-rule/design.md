# Design

## Context

`docs/architecture/pattern-model.md` gives NHK/JBA a column in its table of rule sets, with every
number taken from ITU-R by step 1a, and its own critical difference on SDR content. The pattern
check and the NHK/JBA rule set reached `main` in two separate changes. This change joins them.

## Goals / Non-Goals

**Goals:**

- A pattern verdict under the NHK/JBA guideline that the synthetic set and the tests of the
  pattern model confirm, as they do for the other three rule sets.
- No flash result changes.

**Non-Goals:**

- Offering the NHK/JBA rule set in the command, which waits for the report.
- Letting the NHK/JBA detector reuse ITU-R's frame map on frames below 180 cd/m2, which the
  model allows as a saving and which changes no result.

## Decisions

- The rule reads ITU-R's pair count and area limits from the ITU-R rule set, so the two can't
  drift apart.
- The rule's interpretations are the shared list with `nhk-jba-pattern-numbers-from-itu-r`
  second, as ISO lists its recommendation second. A unit test holds the list to the shared one.
- Detectors stay keyed by photometric model, critical difference and pattern parameters. The
  HDR critical difference of NHK/JBA equals ITU-R's as data, so the two share a detector on PQ
  and HLG content without code of their own.

## Risks / Trade-offs

- On sRGB and SDR video an analysis under ITU-R and NHK/JBA runs two pattern detectors. Each one
  costs its own time and about 46 bytes per pixel.

## Migration Plan

None: no release holds the library.
