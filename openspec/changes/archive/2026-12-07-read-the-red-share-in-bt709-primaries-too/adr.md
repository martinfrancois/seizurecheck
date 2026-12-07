# Decision review

## Does this change make a lasting decision?

Yes. It settles in which primaries the red share is read, which ADR 0048 had tied to the file, and how the red rule is read when a file has two red tests.

## Decision records of this change

- Added docs/adr/0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md:
  a colour is a saturated red when its red share is 0.8 or more in the content's own primaries or
  in BT.709 primaries, and the red rule is read under each of the two tests apart.
- Narrowed docs/adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md by
  ADR 0334: the share is no longer read in the content's own primaries alone.
- Narrowed docs/adr/0291-wcag-red-transitions-run-between-turning-points-of-the-red-share.md by
  ADR 0334: the turning points are followed once under each red test.

## Records in force that this change relies on

- docs/adr/0016-iso-red-flash-definition-for-broadcast-standards.md
- docs/adr/0017-each-rule-set-keeps-its-own-boundaries.md
- docs/adr/0057-luminance-weights-as-the-standards-print-them-and-the-chromaticity-matrix-of-wcag.md
- docs/adr/0069-a-result-names-what-the-red-rule-rests-on.md
- docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md
- docs/adr/0210-red-distances-are-compared-on-the-exact-fractions.md
- docs/adr/0278-cinema-white-p3-keeps-independent-colour-tags.md
- docs/adr/0280-count-synchronized-single-channel-red-excursions.md
- docs/adr/0329-the-version-numbers-restart-at-the-first-release.md
