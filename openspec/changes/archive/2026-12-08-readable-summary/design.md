## Context

`summary::text` printed a verdict line per rule set with its full name, edition and analysis
version, the first failure in the HTML report's sentences with one value per line, and a footer
of sentences. `RULE_SETS` ran ITU-R, Ofcom, WCAG, ISO, Trace, NHK/JBA. `run.rs` decided colour
with `IsTerminal` and `NO_COLOR`.

## Goals / Non-Goals

**Goals:** the answer first; each fact of a shown failure a person needs to act on stays; a pass
fits one screen; lines fit 100 columns where the words allow; no verdict depends on colour.

**Non-Goals:** the analysis and the verdicts; the content of the reports beyond the order, the
short names and the not-checked words.

## Decisions

- `RuleSet::short_name` is defined next to each rule set's limits; `RULE_SETS` holds the
  reader's order, so every output that walks it follows that order. No second display order.
- The report crate's `html/brief.rs` gives the brief words, so the summary's values come from the
  same formatting as the HTML report's (`format::against`). "max N" stands for
  `Comparison::MoreThan`, "below N" for `Comparison::AtLeast`, and an area limit of 0, Trace's,
  reads "any pixel over the count fails".
- `summary::text` lays out columns: the symbol and name, the verdict word, the span, the words.
  Values of a failure wrap between values where each fits the column; other text wraps between
  words. A limit in parentheses is never split.
- Styles come from `anstyle` and reach the terminal through `anstream::AutoStream`, which strips
  them when standard output is no terminal, honours `NO_COLOR`, `CLICOLOR` and
  `CLICOLOR_FORCE`, and enables escape sequences on a Windows console. `--color` takes
  `clap::ColorChoice`, which clap offers without its colour feature.
- Only the symbols are coloured: basic red and green fall below 4.5:1 against the background in
  several default themes, so words keep the theme's text colour.
