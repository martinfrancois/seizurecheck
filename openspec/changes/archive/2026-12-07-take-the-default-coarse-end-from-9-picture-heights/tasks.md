# Tasks

## 1. Tests first

- [x] 1.1 `tests/pattern/default_viewing.rs`: gratings of 160 and 180 pixels a pair fail by
      default and pass from a stated 3.2 picture heights, 320 pixels fail with six pairs, 384
      pass with five, ISO from nine pairs, 640 x 360, a portrait frame, 25 frames per second
- [x] 1.2 The band table in `pattern/band.rs`, `band-period-160` of the synthetic set, and the
      stated pair `viewing-1.6h-period-79` and `viewing-1.6h-period-80` among the limits at 25
      frames per second
- [x] 1.3 The report tests: both distances in the JSON and the HTML report, both figures in
      cycles per degree

## 2. Implementation

- [x] 2.1 `Band::new` takes the coarse limit from 9 picture heights by default
- [x] 2.2 A stripe period carries the cycles per degree from the farthest default distance
- [x] 2.3 The report model, the schema, the HTML report, the mapping and the example reports
- [x] 2.4 The interpretation `pattern-default-viewing-distance`, the pinned digests that hold
      it, and the results on the Trace media recorded again
- [x] 2.5 Eight pattern tests whose numbers come from the band of 3.2 picture heights state
      that distance, and so do the three scenarios of the pattern-analysis spec that pin them

## 3. Records

- [x] 3.1 ADR 0339, the notes in ADR 0022 and ADR 0095, the row in ADR 0165, `docs/README.md`,
      the pattern model, the digests of ITU-R, Ofcom and ISO, and
      `docs/what-a-pass-does-not-cover.md`

## Workflow follow-up

The change is archived in the same pull request. The real-footage results are recorded again as
the last step before the merge.
