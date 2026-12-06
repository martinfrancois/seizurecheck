# Proposal

## Why

`seizurecheck-core` gives a verdict under ITU-R BT.1702-3, Ofcom, WCAG 2.3.1, ISO 9241-391 and the
Trace Center 2024 proposal. The NHK/JBA guideline, which Japanese broadcasters check against,
differs from the broadcast standards among them in three ways: it has no
level for the darker state on SDR content, it allows more flashes while they stay gentle and
short, and it limits scene changes. For HDR content it restates its limits, partly as shares of
the darker state. This change adds the guideline as a rule set, so that a verdict under it covers
luminance flashes, red flashes and scene changes on SDR and HDR content.

## What Changes

- A sixth rule set, the NHK/JBA guideline in its revision of 1 April 2020, with every limit as a
  named constant that cites its rule: a critical difference of 20 cd/m2 or more with no condition
  on the darker state, more than 3 flashes within one second, more than a quarter of the frame,
  the relaxed tier of rule 1 (3), red flashes without the tier, and scene changes.
- PQ and HLG content gets the guideline's reading for HDR content: with a darker state below 160
  cd/m2 a transition is a change of 20 cd/m2 or more and a strong change one above 40 cd/m2, and
  from 160 cd/m2 on they are changes above 1/8 and above 1/4 of the darker state. The critical
  difference of that reading equals the one of ITU-R BT.1702-3 for HDR content, so the two share
  their detection there.
- A rule set can hold a relaxed tier. Where more than the area limit has more flashes than the
  flash limit, such a rule set fails only when the flashing also breaks a limit of the tier: more
  than 5 flashes within one second, a run of transitions stronger than 40 cd/m2, or more than 2
  seconds in a row, each on more than the area limit. Flashing that stays within the tier passes
  and draws a warning.
- A rule set can hold a rule for scene changes. A scene change is a frame in which at least 80%
  of the pixels have a transition stronger than 40 cd/m2. Scene changes are counted like the
  transitions of a pixel, and more than 3 runs within one second fail.
- A failure names the limit it breaks: the flash limit, one of the three limits of a relaxed
  tier, or the limit on scene changes. A failure for the duration says from which transition to
  which the flashing lasted.
- A result lists warnings. The only kind so far is a pass through the relaxed tier.
- A critical difference can have no condition on the darker state.
- A relaxed tier and a rule for scene changes hold one strength limit for SDR content and one
  for PQ and HLG content, and a strength limit can be a share of the darker state from a level
  on.
- The analysis measures a relaxed tier and scene changes on the whole frame, from every
  transition. It refuses a rule set that combines either with an area limit in a window or with
  an admission rule. No rule set does.
- The Trace Center's experimental set `scene_30fps_0p1rl` joins the tests. It is built around a
  threshold of 20 cd/m2, so it checks the logic of the scene-change rule with that threshold in
  place of the guideline's 40 cd/m2.
- The rule set starts at analysis version 1, with a pinned digest of its results on the 138 Trace
  videos for ITU-R BT.1702-3 and the 12 of the scene set. The versions and digests of the other
  five rule sets stay as they are.
- The rule set has the stable identifier `nhk-jba-2020` and is no proposal.
- The command offers the rule sets whose results the report can show. That leaves out the
  NHK/JBA guideline until the report has a place for the limits of the tier, its warning and
  scene changes.
- The guideline's rule 3 on regular patterns and the warning for extended flashing follow in
  later changes.

## Capabilities

### New Capabilities

- `nhk-jba-guideline`: the limits of the NHK/JBA guideline that seizurecheck checks a video against,
  and the display the rule set assumes.

### Modified Capabilities

- `flash-analysis`: a result lists warnings, a failure names the limit it breaks, a relaxed tier
  and scene changes as stages per rule set, the order of failures, the stages that are shared on
  SDR and on HDR content, one more rule set the analysis refuses, and what the digests cover.
- `command-line`: the help, a run without `--standard` and the refusal of an identifier go by
  the rule sets the command offers, which are the ones whose results the report can show.

## Impact

- `seizurecheck-core`: `RULE_SETS` has six entries, with `NHK_JBA_2020` last. `RuleSet` gains the
  fields `relaxed_tier` and `scene_change`, `RuleSetId` the variant `NhkJba`, `ReliedOn` the
  variants `SdrContent`, `RelaxedTier` and `RelaxedDurationFromTheStartOfTheSecond`, `Failure`
  the field `limit`, `RuleSetResult` the field `warnings` and `AnalysisError` the variant
  `TierOrSceneChangesNotOnTheWholeFrame`. `CriticalDifference::darker_state_below_cd_m2` becomes
  an `Option`. New public types are `RelaxedTier`, `SceneChangeRule`, `StrengthLimit`,
  `ShareOfTheDarkerState`, `Limit`, `Warning` and `WarningKind`.
- The results of the five existing rule sets do not change: their digests are the ones pinned
  before.
- Analysed next to the five others, the guideline needs 59 bytes per pixel more, 122 MB for a
  1920 by 1080 video: 46 for the run rings of its luminance transitions and their admitted
  transitions, 5 for its detection stage with the luminance each transition is measured from,
  and 8 for the strength of its runs. On PQ and HLG content it adds 58, because it shares the
  detection stage of ITU-R BT.1702-3. The measured memory and time are in the decision record
  on the relaxed tier.
- `seizurecheck-cli`: the command offers the five other rule sets and not this one, because the
  report can't show every limit of a relaxed tier, two failures of one kind at once or scene
  changes yet. Its mapping refuses a result that holds any of them, so none can reach a report
  in a wrong form. The report does not change.
