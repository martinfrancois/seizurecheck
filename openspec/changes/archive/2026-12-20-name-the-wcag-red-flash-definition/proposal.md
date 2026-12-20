## Why

The WCAG rule set gave its edition as "text of WCAG 2.2, measured with the current red definition".
A reader who does not know that WCAG has had two definitions of a red flash learns nothing from
"the current red definition"
([issue 585](https://github.com/martinfrancois/seizurecheck/issues/585)). The text shows in
`--help`, the JSON report and the HTML report.

## What changes

The edition becomes "text and red flash definition of WCAG 2.2, not the WCAG 2.0 red formula". It
names the definition seizurecheck measures with and the one it does not. No verdict, option or exit
code changes.

## Capabilities

### Modified capabilities

- `wcag-2-3-1`: the rule set names the red flash definition it follows.

## Impact

`crates/seizurecheck-core/src/rule_set/wcag_2_3_1.rs`, the tests that pin the edition, the example
reports of `seizurecheck-report` and the smoke test's report digest. The pinned report digests of
the real footage change with the text. The integration of the 0.5.0 changes records them again, once
for all of them.
