# Proposal

## Why

Five sentences in real reports say something other than what seizurecheck found:

- Under a fail of the NHK/JBA guideline, the relaxed-tier warning says "the video passes only
  under the tier of this rule set that allows more flashes for a short time". The video fails.
  The warning means that the flashing of its time span stays within the limits only under the
  relaxed tier.
  ([issue 119](https://github.com/martinfrancois/seizurecheck/issues/119))
- The motion note in the HTML report ends "The still frames of the HTML report show which it
  is.", as if the HTML report were another document.
  ([issue 120](https://github.com/martinfrancois/seizurecheck/issues/120))
- The line of a scene-change failure reads "Scene changes: Limit: scene changes; at least 4 scene
  changes ...": a label where the other lines give the limit and the finding.
  ([issue 121](https://github.com/martinfrancois/seizurecheck/issues/121))
- The sentences under a failure name interpretations by their identifiers, such as
  `srgb-content-on-a-200-cd-m2-screen`, in the middle of prose.
  ([issue 122](https://github.com/martinfrancois/seizurecheck/issues/122))
- Words that turn from black to white while their background turns from white to black flash, and
  all of their transitions are balanced. The motion note then tells the reader that motion makes
  such transitions, and a reader may dismiss a real flash.
  ([issue 123](https://github.com/martinfrancois/seizurecheck/issues/123))

A reading of a full pass, a fail on several rule sets with warnings and a refusal found more:
"a 11 x 8 pixel window", a heading "Evidence behind the limits that failed" over notes about limits
that did not fail, a viewing-condition note that left out the rule sets with a pattern rule, and a
summary list of interpretations without the identifiers the lines above it use.

## What Changes

- The relaxed-tier warning reads "Relaxed tier, `<start>` to `<end>`: the flashing in this time
  span stays within the limits only under the tier of this rule set that allows more flashes for a
  short time."
- The HTML report ends the motion note with "The still frames of this report show which it is."
  The summary and the JSON report keep "of the HTML report".
- A scene-change failure gives no "Limit:" label. Its area reads "100% of the frame (80% or more
  makes a frame a scene change)".
- Each interpretation carries its applied reading, the "Applied reading" column of ADR 0165's
  table, and the sentences under a failure name it as "`<applied reading>` (`<id>`)". The JSON
  report gives the reading in a new field `applied_reading`. The schema goes from version 2.3 to
  2.4. Nothing is removed or renamed.
- The words of `motion-counts-as-flashing` name areas that flash in opposite directions and say
  that the verdict is a fail either way. When the note appears does not change.
- A window phrase takes "an" before a number said with a vowel first: "an 11 x 8 pixel window".
- Where the start of a relaxed tier and a count that fails share a line in the chart, the label
  gives the count that fails first: "Limit for red flashes: 6, more than 6 fails; relaxed tier for
  luminance flashes above 6". Before, "more than 6 fails" followed the tier, which allows more.
- The summary heads the evidence notes "Evidence behind the limits of the rule sets that fail:",
  lists each interpretation with its identifier, and names the rule sets with a pattern rule
  among those that assume the default viewing condition.
- No verdict, number, result digest or analysis version changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `report`: the field `applied_reading`, schema version 2.4, the scene-change line, the
  relaxed-tier warning, the HTML report's own still frames, and the sentences under a failure.
- `flash-analysis`: the words of `motion-counts-as-flashing`.
- `command-line`: the scene-change line, the sentences under a failure, the list of
  interpretations, the evidence heading and the viewing-condition note of the summary.

## Impact

- `seizurecheck-core`: `Interpretation::applied_reading`, `RuleSet::applied_reading_of`, the words of
  `motion-counts-as-flashing`.
- `seizurecheck-report`: the model, the generated schema, the HTML view and the checked-in example
  reports.
- `seizurecheck-cli`: the mapping, the decoder's interpretations and the summary.
- `xtask`: the pinned digest of the smoke test, which covers the whole JSON report.
- Docs: `docs/reading-the-output.md`, `CONTEXT.md`, ADR 0166, and the lines that narrow ADR 0158
  and ADR 0165.
