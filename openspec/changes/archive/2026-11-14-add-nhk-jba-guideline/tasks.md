# Tasks

## 1. Source and threshold colours

- [x] 1.1 Read the guideline's Japanese text and check `docs/standards/nhk-jba-2020.md` and the
      table of the analysis model against it
- [x] 1.2 Search greys exactly 20 and 40 cd/m2 apart, one unit below 20 and one unit above 40,
      with both states below and above 160 cd/m2, and the code values of SDR video on both sides
      of 20 and 40 cd/m2, with 60-digit decimal arithmetic outside the code base

## 2. Rule set

- [x] 2.1 Extend `crates/seizurecheck-core/tests/rule_set.rs`: the clauses, the critical difference
      without a level for the darker state, the relaxed tier, the scene-change rule and the
      strength limit at its boundary under both comparisons
- [x] 2.2 Add `RelaxedTier`, `SceneChangeRule` and `StrengthLimit`, make the level for the
      darker state optional, and add `NHK_JBA_2020` with its interpretations as the last entry
      of `RULE_SETS`

## 3. Tests of the analysis

- [x] 3.1 Write `tests/flash/nhk_jba/`: the critical difference, the count, the window edge and
      the area of rule 1, each limit of the relaxed tier on both sides, red without the tier,
      scene changes by count, area, strength and direction, the frame rates 24, 30,000/1,001 and
      60, SDR video at 8 and 10 bit, and what a failure and a warning hold
- [x] 3.2 Add the Trace set `scene_30fps_0p1rl` with its own threshold, and extend the digest
      test to the limit of a failure, the warnings and the scene set
- [x] 3.3 Keep the tests of the five other rule sets on those five, so that a sixth entry of
      `RULE_SETS` does not change what they assert, and analyse the Trace videos for ITU-R
      BT.1702-3 against the guideline too

## 4. Analysis

- [x] 4.1 Add the limit of a failure and the warnings of a result
- [x] 4.2 Keep the luminance each transition is measured against, the newest run that reached
      each ring place a limit asks about, and rings as long as the highest limit a rule set asks
      about
- [x] 4.3 Implement the relaxed tier and the scene changes until `cargo test -p seizurecheck-core`
      passes, and refuse a rule set that combines either with a window or an admission rule
- [x] 4.4 Break each limit in the code in turn and see the tests of that limit fail, since the
      tests of group 3 could not compile before the types of 4.1 existed
- [x] 4.5 Check that the five digests pinned before still match, and pin the digest of the new
      rule set at analysis version 1

## 5. HDR content

- [x] 5.1 Search 10-bit PQ and HLG code values on both sides of 20 cd/m2, an eighth of the darker
      state, 40 cd/m2 and a quarter of the darker state, and colours at exactly 160 cd/m2, with
      60-digit decimal arithmetic outside the code base
- [x] 5.2 Write `tests/flash/nhk_jba/hdr.rs` and the unit tests of the strength limit as a share
      of the darker state, and see the tests of the HDR limits fail against the SDR limits
- [x] 5.3 Add the critical difference and the strength limits for PQ and HLG content, pick them
      by the transfer function, and list the interpretation for the content analysed

## 6. Measurement and records

- [x] 6.1 Add the rule set to the example `analysis_speed`, and measure time per frame and peak
      memory with and without it, on this change and on the commit before it
- [x] 6.2 Write the decision records on how the relaxed tier is measured and on what a result
      reports, and run `cargo xtask check-adr`

## 7. Documents

- [x] 7.1 Update `README.md`, the crate documentation and
      `docs/architecture/analysis-model.md` to say what exists now, and check each against the
      code

## 8. Command

- [x] 8.1 Give the rule set its identifier `nhk-jba-2020`, and extend the tests of the
      identifiers and of the proposals to six rule sets
- [x] 8.2 Write the tests that the command does not offer the rule set and that the mapping
      refuses its result, then make the command offer only the rule sets the report can show
- [x] 8.3 Write the decision record on what the command offers, and file the issue for the
      report

## 9. Finish

- [x] 9.1 Run `ci/run` until it prints "All checks passed."

## Workflow follow-up

- Archive this change in the same pull request: `openspec archive add-nhk-jba-guideline --yes`
- Run `ci/run` again after archiving
