# Proposal

## Why

ITU-R BT.1702-3, Ofcom and ISO 9241-391 limit regular patterns as well as flashes, and seizurecheck
said so in every report: it does not check them yet, so a pass says nothing about them. The
merged pattern model (`docs/architecture/pattern-model.md`) says how to find a pattern, when it
counts and which limit it breaks. This change builds it into the analysis core and the report.

## What Changes

- The analysis core finds regular patterns in each frame, by chains of edges along scan lines in
  four directions, the frame map, the time on screen, motion classes and connected patterns, as
  the pattern model specifies. Rule sets with equal parameters share one detector.
- ITU-R BT.1702-3, Ofcom and ISO 9241-391 get a pattern rule as data: the stripe pairs, the area
  limits of 40% for stationary and 25% for changing patterns, the time on screen of 0.5 s, the
  exemption of flowing patterns and of checkerboards, and the interpretations each relies on.
  WCAG 2.3.1 and the Trace Center 2024 proposal have no pattern rule, and their results say so.
- A result holds pattern failures, stationary or changing, and four warnings: patterns that add
  up, an uncounted pattern, a flowing pattern and a short pattern. A pattern failure fails the
  verdict.
- The analysis versions of ITU-R BT.1702-3, Ofcom and ISO 9241-391 go from 3 to 4. Their
  results on Trace's test media get new digests, whose flash part keeps the digests it had.
- The report gets the failure kinds `stationary_pattern` and `changing_pattern`, the quantity
  `stripe_pairs`, the four warning kinds, and a flag per rule set that says whether its text
  has a pattern rule. Its schema goes from 1.2 to 1.3, and the HTML report names each of them.
- The core's list of what seizurecheck does not check yet is empty.
- The command gives no verdict while a result holds a pattern failure or warning, until it maps
  them into the report. A run without pattern findings is unchanged.
- The pattern rule of NHK/JBA is not part of this change. Its rule set came to `main` while this
  change was under way, and the rule follows in a change of its own.

## Capabilities

### New Capabilities

- `pattern-analysis`: how the analysis core finds regular patterns, when they count, what a
  pattern failure and a pattern warning hold, and how rule sets share the work.

### Modified Capabilities

- `itu-r-bt1702`, `ofcom-annex-1`, `iso-9241-391`: the pattern rule of each rule set and its
  analysis version 4.
- `wcag-2-3-1`, `trace-2024-proposal`: the text has no pattern rule.
- `flash-analysis`: a result holds the pattern result, and a pattern failure fails the verdict.
- `report`: pattern failures, pattern warnings, the pattern rule flag, schema version 1.3, and an
  empty list of what seizurecheck does not check yet.

## Impact

- `crates/seizurecheck-core`: the module `pattern`, the field `RuleSet::pattern` with `PatternRule`,
  the field `RuleSetResult::pattern`, 22 interpretations of the pattern check, and
  `NOT_CHECKED_YET` emptied.
- `crates/seizurecheck-report`: new enumeration values, the field `pattern_rule`, schema 1.3.
- `crates/seizurecheck-cli`: fills `pattern_rule`, and refuses a run whose result holds pattern
  findings until the mapping comes.
- Cost per 1920 x 1080 frame and detector, measured on one thread of a shared machine: 36 ms for
  a uniform grey frame, 83 ms for stripes with a period of 20 pixels and 150 ms for binary noise,
  against targets of 30, 100 and 165 ms. A detector holds 72 to 87 MB at that size.
