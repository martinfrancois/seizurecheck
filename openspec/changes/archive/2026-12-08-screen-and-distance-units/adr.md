## Decision review

[ADR 0369](../../../../docs/adr/0369-a-screen-and-a-distance-are-stated-with-their-units.md)
records martinfrancois's decisions of 2026-12-07 (the units, `in` for the inch, the unit
required, one parser) and the agent's: one option for the diagonal or the width and height, a
diagonal in the video's own shape, lengths in whole micrometres up to 1 km, both options required
together, and the words the summary and the reports give. It names the options that lost: a 16:9
screen with an `--aspect` option, one option per unit, and whole millimetres with a conversion
example. It narrows ADR 0070, ADR 0106 and ADR 0362.

The removal of `--screen-mm` and `--viewing-distance-mm` without an alias follows
[ADR 0357](../../../../docs/adr/0357-breaking-changes-stay-allowed-until-1-0-0.md). The analysis
versions stay 1 ([ADR 0329](../../../../docs/adr/0329-the-version-numbers-restart-at-the-first-release.md)).
