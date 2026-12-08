## Why

On 2026-12-07 martinfrancois found the summary of ADR 0355 still hard to read: each rule set took
a line of up to 146 characters for its full name, edition and analysis version, each failure a line
for its kind, span and clause and a line per value, and the footer six sentences. The rule sets
came in the order of the code, ITU-R first, while the README lists them by audience, WCAG first
([issue 575](https://github.com/martinfrancois/seizurecheck/issues/575)). The words "flashes on a
moving object" read to a first-time reader as the opposite of "Motion counts as flashing"
([issue 571](https://github.com/martinfrancois/seizurecheck/issues/571)).

## What Changes

- The first line is the answer in bold, "✘ Fails N of M rule sets" or "✔ Passes M of M rule
  sets", with "exit code N" at the right edge of the rule sets' rows.
- One row per rule set by its short name in bold, with the verdict word and, for a fail, the time
  span of its first failure, what failed and each value against its limit, aligned in columns
  and wrapped at 100 columns. "+N more failures" ends the failure. A warning takes a row of its
  own.
- After the rule sets, labelled values: Checked, Note, Screen, Not checked, Report and Help. The
  screen line reads "set yours (example): --screen-mm 509x286 --viewing-distance-mm 711".
- The clause, the edition, the analysis version, the sentence on what a flash is and the count of
  interpretations leave the summary; the reports keep them.
- On a terminal the ✘ is red, the ✔ green, through anstream; `--color auto|always|never`.
- `RULE_SETS` takes the reader's order: WCAG 2.3.1, Trace 2024 proposal, ISO 9241-391, ITU-R BT.1702-3,
  Ofcom, NHK/JBA. Every output follows it. Each rule set has a `short_name`, which the JSON
  report, the HTML verdict list and `--help` give.
- The not-checked case reads "flashes on an object that moves across the picture".

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: the help, the summary's layout and words, colour and `--color`, the screen
  lines, the time range line, the report line.
- `report`: the order of the rule sets, their short names and the words of the not-checked case.

## Impact

`crates/seizurecheck-core/src/rule_set.rs` and each rule set, `analysis/result.rs`; the report
crate's `model.rs`, `html/brief.rs`, `html/mod.rs`, `html/view.rs`, the schema and the example
reports; the CLI's `summary.rs`, `run.rs`, `arguments.rs`, `mapping.rs` and `Cargo.toml` with
anstream; the tests of the three crates; ADR 0362 with notes in ADR 0114, 0154, 0159, 0289 and
0355; `README.md`, `docs/reading-the-output.md`, `docs/README.md` and the pages that used the old
words. The analysis and the verdicts do not change.
