# Proposal

## Why

The analysis core judges six rule sets and regular patterns under four of them, and the command
shows less. It does not offer the NHK/JBA guideline, because the report has no place for the
limits of its relaxed tier, its scene changes or the warning for a pass through the tier
([ADR 0088](../../../../docs/adr/0088-the-command-offers-a-rule-set-once-the-report-can-show-its-results.md)).
And it ends a run with exit code 2 when the pattern check finds a failure or a warning, because
the mapping does not fill the pattern kinds the report already has. Both are safe and of little
use: a striped video gets no verdict, and nobody can check a file against the NHK/JBA guideline
from the command.

Issues: [Offer the NHK/JBA guideline in the command](https://github.com/martinfrancois/seizurecheck/issues/41),
[Put pattern failures and warnings into the command's reports](https://github.com/martinfrancois/seizurecheck/issues/50),
[Check the Pokemon rebuild under NHK/JBA](https://github.com/martinfrancois/seizurecheck/issues/28).

## What Changes

- The command offers all six rule sets. `seizurecheck --help` lists `nhk-jba-2020`, and a run without
  `--standard` checks it.
- A failure names the limit it breaks: the flash limit, the flashes, strength or duration of the
  relaxed tier, the limit on scene changes, or the area limit of a pattern rule. A failure of the
  tier's strength gives the strength limit, and one of its duration gives the two transitions
  the duration runs between and the duration against 2 s.
- A failure for scene changes has the kind `scene_change`, the count of scene changes against
  the limit of 3, and the pixels of the largest scene change against 80% of the frame.
- A failure of a pattern rule has the kind `stationary_pattern` or `changing_pattern`, the stripe
  pairs against the pairs that count, the pattern area against the area limit, the shortest and
  the longest stripe period, the even pixels and the onset, and says when its clause is a
  recommendation.
- Warnings reach the report: a pass through the relaxed tier, and the pattern warnings. Each
  warning gives its area against the limit it is over, and an uncounted pattern the pixels
  dropped for each of its two reasons.
- A rule set gives a count limit per kind and effect: luminance flashes under NHK/JBA have the
  limit above which the relaxed tier applies and the one above which they fail.
- Where failures of one kind overlap, as the strength and the flashes of the tier can, the count
  stretches of the chart split at their ends and take the higher count.
- A pattern finding is a verdict now, not a reason for exit code 2.
- The plain-text summary prints the limit of each failure and every warning in the words of the
  HTML report.
- The JSON schema goes to version 2.1: new fields `limit`, `recommendation` and `pattern` on a
  failure, `area` and `uncounted` on a warning, `effect` on a count limit. Nothing is removed or
  renamed.
- The Pokemon rebuild is checked under NHK/JBA too.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: every rule set is offered; pattern findings and the results of the NHK/JBA
  guideline get a verdict and a report; the summary prints limits and warnings.
- `report`: the limit of a failure, the area of a warning, count limits with an effect, split
  stretches, the words for each, and schema version 2.1.

## Impact

- `crates/seizurecheck-report`: model, schema, HTML view, template, tests and examples.
- `crates/seizurecheck-cli`: mapping, still frames, summary, tests, help.
- `crates/seizurecheck-core`: the enums the mapping matches are no longer `#[non_exhaustive]`; no
  analysis code changes. `tests/documented_cases.rs` and `seizurecheck_testgen::documented` gain the
  NHK/JBA expectation of the Pokemon rebuild.
- Docs: `README.md`, `docs/reading-the-output.md`, `docs/reference-set/`, ADR 0147 superseding
  ADR 0088, ADR 0148 replacing a bullet of ADR 0110.
- The real-footage results record a sixth rule set.
