---
status: accepted
date: 2026-12-07
decision-makers: [martinfrancois, implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# The summary is one aligned line per rule set in the reader's order

Narrowed by [ADR 0369](0369-a-screen-and-a-distance-are-stated-with-their-units.md): the hint
reads "set yours (example): --screen 23in --distance 71cm", and a stated screen gives each value
as the user gave it and in millimetres.

Narrowed by [ADR 0430](0430-the-report-states-the-frame-count-frame-rate-scan-codec-and-container.md):
the footer starts with a line labelled "Video" that gives the frame count and the format, and a
pass takes 16 lines.

Narrowed by [ADR 0453](0453-the-verdict-names-the-stricter-side-every-failure-rests-on.md): a
fail whose every failure rests on the stricter side of a point the text is silent on names that
reading on the rule set's first row, before its failures.

Narrowed by [ADR 0431](0431-the-default-pattern-band-reaches-from-3-to-9-picture-heights.md):
patterns are seen from 3 to 9 screen heights by default, and the line labelled "Screen" says so.

## Context and Problem Statement

[ADR 0355](0355-the-summary-gives-the-answer-first-and-leaves-the-details-to-the-reports.md)
cut the summary to the answer, the first failure of each rule set and the facts a user can act
on. On 2026-12-07 martinfrancois still found it hard to read: "the output isn't very readable
IMO", and asked to "consider also making use of bold where appropriate and potentially even
colors as long as contrast etc. stays good". Each rule set took a line of up to 146 characters
for its full name, edition and analysis version, each failure a line for its kind, span and
clause and a line per value in the words of the HTML report, and the footer six sentences. The
rule sets came in the order of the code, ITU-R first, while the README lists them by audience,
WCAG first ([issue 575](https://github.com/martinfrancois/seizurecheck/issues/575)). And the
footer's "flashes on a moving object" read to a first-time reader as the opposite of the
README's "Motion counts as flashing"
([issue 571](https://github.com/martinfrancois/seizurecheck/issues/571)).

How should the summary lay out the verdicts, in which order, with which styles, and what moves
to the reports?

## Decision Drivers

* The reader's time is precious: the first line is the answer.
* A summary must never make a fail look like a pass or hide that something failed, and nothing
  may depend on colour.
* For each failure shown, the summary keeps which rule set, where (the time span), why (each
  measured value against its limit), how many more there are, and the motion hint where it
  applies. Each word stays true to the rule: "max 6" only where more than 6 fails.
* Text keeps a contrast of at least 4.5:1, 7:1 where the theme allows, in the README's demo
  themes and in common default terminal themes.
* One order of the rule sets, defined once, for every output.
* Lines fit 100 columns where the words allow.
* martinfrancois's mock-up of 2026-12-07, relayed by the coordinator: a verdict line with the exit
  code, one aligned block per rule set by short name, a footer of labelled values, and his later
  word for the screen lines, "set yours (example): --screen-mm 509x286 --viewing-distance-mm
  711".

## Considered Options

* Aligned blocks by short name, a labelled footer, bold names and a coloured symbol
* The same, with the verdict words and the verdict line in red and green too
* The summary of ADR 0355 with bold and colour added

## Decision Outcome

Chosen option: "Aligned blocks by short name, a labelled footer, bold names and a coloured
symbol", because it puts the answer and every failure's span, values and limits in columns a
reader scans, and keeps every word at the contrast of the theme's own text.

The summary is, in this order:

1. The answer, in bold: "✘ Fails 6 of 6 rule sets" or "✔ Passes 6 of 6 rule sets", and "exit
   code 1" at the right edge of the rule sets' lines. A check of a time range follows on a line
   labelled "Checked".
2. One block per rule set, in the order of `RULE_SETS`, by its short name in bold: the symbol,
   the name, the word "fail" or "pass", and for a fail the time span of its first failure, what
   failed and each value against its limit, such as "luminance flashes: 7+ transitions a second
   (max 6), 56.2% of the frame (max 25%)". "max N" stands where more than N fails, "below N"
   where N or more fails, and the Trace proposal, which tests the area of each transition before
   it counts it, reads "any pixel over the count fails" in place of an area limit. A failure
   of a relaxed tier says "(relaxed tier)" after its kind, since its limits are the tier's.
   Under the tier's strength or duration limit the count is the one above which the tier
   applies, which caps nothing alone, so it reads "(more than 6)", and the duration gives when
   the flashing began. The
   motion hint of [ADR 0289](0289-the-motion-note-says-that-a-failure-from-motion-alone-may-be-a-false-alarm.md)
   follows the values, then "+N more failures". Each warning gets a row of its own with its span.
   Words wrap at 100 columns, the values of a failure between one value and the next where
   each fits, never inside a limit in parentheses, each continuation under the start of its
   column.
3. A footer of labelled values: "Note" for each notice about the file, "Screen" for the viewing
   condition, "Not checked" with the address of what a pass does not cover, "Report" for the
   HTML report and "Help" for `docs/reading-the-output.md`.

The screen takes two lines with the default:

```text
Screen       assumed 1920×1080 full screen, patterns seen from 3.2–9 screen heights away
             set yours (example): --screen-mm 509x286 --viewing-distance-mm 711
```

The display of 1920 x 1080 CSS pixels sets the window of WCAG and the Trace proposal
([ADR 0021](0021-viewing-condition-default-with-override.md)), and the band of distances is the
pattern rule's ([ADR 0339](0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md)),
so the line says "patterns seen from", not "viewers". A stated screen in millimetres and one
distance replace both for one setup
([ADR 0070](0070-a-stated-viewing-condition-is-a-screen-in-millimetres-seen-head-on.md)); "set
yours" carries that, and 509 x 286 mm seen from 711 mm is a 23-inch screen at 71 cm. With a
stated screen the line reads "509×286 mm, seen from 711 mm, as you stated".

The verdict line and the names are bold. Only the symbols are coloured, ✘ red and ✔ green in the
terminal's basic ANSI colours, which each theme draws in its own shades; no text is dim or grey.
The words keep the theme's text colour, because basic red and green fall to 2.2:1 to 3.6:1
against the background in several default themes (table under More Information). The shape of
the symbol and the word carry the verdict without colour. anstream, from the maintainers of clap
and built on the anstyle styles that clap already brings, writes the styles to a terminal and
strips them otherwise, honours `NO_COLOR`, and turns colour on in a Windows console; `--color
auto|always|never` takes clap's `ColorChoice`, which clap offers without its colour feature.
With `auto` only a terminal gets colour, so `CLICOLOR_FORCE`, which anstream honours, colours no
pipe. The README's demo themes set red and green to shades of 7:1 or more.

`RULE_SETS` itself is in the reader's order: WCAG 2.3.1, Trace 2024 proposal, ISO 9241-391, ITU-R
BT.1702-3, Ofcom, NHK/JBA. The summary, the HTML and JSON reports and `--help` take it, and each
rule set's `short_name` is defined once next to its limits. The JSON report gains `short_name`,
and its schema says that a caller finds a rule set by `id`. The test helpers that compared
verdicts by their position in `RULE_SETS` now find each rule set by its identifier, and the
expected verdicts of all six follow the new order. A second, display-only order would be a
second list to keep in step.
The Trace short name is "Trace 2024 proposal", as the writing rules ask wherever a user meets the
proposal; the coordinator chose it over "Trace 2024" on 2026-12-08.

The not-checked case reads "flashes on an object that moves across the picture" in every report,
the schema and the docs, so it can't be read as "motion", which counts as flashing.

The editions, analysis versions, clauses, the sentence on how transitions make flashes, and the
count of interpretations move to the reports, as do what the pattern check found and the note on
a recommendation. The reports keep everything they held.

This record narrows
[ADR 0355](0355-the-summary-gives-the-answer-first-and-leaves-the-details-to-the-reports.md) (the
layout, and what leaves the screen),
[ADR 0114](0114-the-summary-uses-the-words-of-the-html-report.md) (the summary takes brief words
from the report crate, formatted by the same code, in place of the HTML report's sentences),
[ADR 0154](0154-the-command-checks-a-time-range-given-with-from-and-to.md) (the time range in one
labelled value),
[ADR 0289](0289-the-motion-note-says-that-a-failure-from-motion-alone-may-be-a-false-alarm.md)
(the motion hint in one clause after the values),
[ADR 0159](0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md) (the
words of the not-checked case),
[ADR 0356](0356-a-run-writes-the-html-report-without-being-asked.md) (the line labelled "Help"
follows the report's path) and
[ADR 0335](0335-messages-printed-to-a-terminal-replace-control-characters.md) (the path keeps its
spaces).

### Consequences

* Good, because the failing demo clip takes 23 lines in place of 41, and each rule set's block
  starts with its verdict at the same column.
* Good, because a reader of any output meets the rule sets in the README's order.
* Bad, because the summary no longer names the clause a failure broke; the HTML report gives it
  next to the still.
* Bad, because colour marks only one character a rule set, a weaker cue than coloured words.
* Neutral, because the JSON report's `rule_sets` change order; no release has been made, so no
  reader of an older report exists ([ADR 0357](0357-breaking-changes-stay-allowed-until-1-0-0.md)).

### Confirmation

`the_summary_of_a_pass_starts_with_the_answer_and_fits_one_screen` and
`the_summary_of_a_fail_names_each_failure_under_its_rule_set` in
`crates/seizurecheck-cli/tests/reports.rs` pin a whole summary of each.
`the_rule_sets_come_in_the_order_of_the_readme` and
`each_rule_set_has_the_short_name_of_the_readme` in `crates/seizurecheck-core/tests/rule_set.rs`
hold the order and the names; the CLI tests check the order in the summary, `--help` and both
reports. `the_summary_is_coloured_only_where_asked` in `crates/seizurecheck-cli/tests/cli.rs`
checks `--color`, `NO_COLOR` and `CLICOLOR_FORCE`.

## Pros and Cons of the Options

### Aligned blocks by short name, a labelled footer, bold names and a coloured symbol

The layout of the Decision Outcome: a row per rule set in columns, labelled lines after it, bold
for the answer and the names, and colour on the ✘ and ✔ only.

* Good, because every word keeps the theme's text contrast.
* Good, because the answer and the verdicts read from the left edge.
* Bad, because the clause and the edition are one click further away.

### The same, with the verdict words and the verdict line in red and green too

The same layout, with the words "fail" and "pass" and the first line in red or green as well.

* Good, because colour shows the verdicts from further away.
* Bad, because the words would fall below 4.5:1 in several default themes, such as red on the
  dark background of Windows Terminal and green on the white of xterm and macOS Terminal.

### The summary of ADR 0355 with bold and colour added

The summary of ADR 0355 as it is, a line for each name, failure and value, with bold names and
coloured verdicts.

* Good, because nothing moves.
* Bad, because the names, editions and clauses still take a line each and wrap at 100 columns,
  which martinfrancois found hard to read.

## More Information

Contrast against the background, computed with the WCAG formula for each theme's text and its
basic red and green:

| Theme | Background | Text | Red | Green |
| --- | --- | --- | --- | --- |
| README demo, light | `#ffffff` | 15.8 | `#a40e26` 7.9 | `#116329` 7.4 |
| README demo, dark | `#0d1117` | 16.0 | `#ff7b72` 7.5 | `#3fb950` 7.4 |
| xterm, white background | `#ffffff` | 21.0 | `#cd0000` 5.8 | `#00cd00` 2.2 |
| xterm, black background | `#000000` | 21.0 | `#cd0000` 3.6 | `#00cd00` 9.7 |
| macOS Terminal Basic | `#ffffff` | 21.0 | `#990000` 8.9 | `#00a600` 3.3 |
| GNOME Terminal default dark | `#171421` | 11.6 | `#c01c28` 3.0 | `#26a269` 5.6 |
| GNOME Terminal light | `#ffffff` | 18.1 | `#c01c28` 6.1 | `#26a269` 3.3 |
| Windows Terminal Campbell | `#0c0c0c` | 12.2 | `#c50f1f` 3.2 | `#13a10e` 5.7 |
| VS Code Dark Modern | `#1f1f1f` | 10.3 | `#f14c4c` 4.6 | `#23d18b` 8.3 |
| VS Code Light Modern | `#ffffff` | 11.2 | `#cd3131` 5.1 | `#107c10` 5.4 |
| iTerm2 default | `#000000` | 12.4 | `#c91b00` 3.6 | `#00c200` 8.7 |
| Solarized dark | `#002b36` | 4.7 | `#dc322f` 3.2 | `#859900` 4.7 |
| Solarized light | `#fdf6e3` | 4.1 | `#dc322f` 4.3 | `#859900` 3.0 |

The demo themes reach 7:1 for every colour. Elsewhere the coloured ✘ and ✔ are graphics next to
a word that says the same, and the words keep the text colour, which reaches 4.5:1 in every theme
listed but Solarized light, whose own text colour stays at 4.1:1.

Measured on 2026-12-08 with the release build, `--threads 8`, before on main at 8ad60b77 and
after on this change: lines, the longest line in characters, and rows in a terminal 100 columns
wide. The longest line after is an address; every other line fits 100 columns.

| File | Before | After |
| --- | --- | --- |
| `intro.mp4`, the demo that passes | 19 lines, 133, 24 rows | 15 lines, 104, 16 rows |
| `teaser.mp4`, the demo that fails | 41 lines, 146, 49 rows | 23 lines, 104, 24 rows |
| A real-footage clip that fails six rule sets | 43 lines, 145, 53 rows | 26 lines, 104, 27 rows |

A first-time reader, a model given only the two screen lines, read "set yours (example)" as a
request for its own screen's size and distance, wrote `--screen-mm 600x340
--viewing-distance-mm 1000` for a 600 by 340 mm screen seen from 1 m, and would not copy the
example's numbers. It found "3.2–9 screen heights" harder to place;
`docs/reading-the-output.md` explains the band.
