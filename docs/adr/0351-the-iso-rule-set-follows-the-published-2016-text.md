---
status: accepted
date: 2026-12-07
decision-makers: ["implementing coding agent; martinfrancois approved on 2026-12-07 that the code cite the published ISO text directly in place of the draft status"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The ISO rule set follows the published 2016 text

## Context and Problem Statement

The ISO 9241-391 rule set was built from the German draft E DIN EN ISO 9241-391:2014-04 and from
public summaries, because nobody on the project had read the published text.
[ADR 0009](0009-six-rule-sets-in-version-1.md) therefore made every ISO verdict a provisional
verdict, with a mark in the JSON report, a note in the HTML report and the word "provisional" after
the verdict in the summary. It said the label can come off once someone checks the rule set against
the 2016 edition.

The published text, ISO 9241-391:2016 (first edition of 1 February 2016, adopted without change as
EN ISO 9241-391:2016), was read in full on 2026-12-07 and compared point by point with the draft
and with the rule set. Every number, unit and comparison word that decides a verdict is the same:

| Limit | ISO 9241-391:2016 |
| --- | --- |
| Luminance flash | opposing changes of 20 cd/m2 or more, darker image below 160 cd/m2 (5.2.1 a)), over more than a quarter of the displayed screen area at the same time (5.2.1 b)), more than 3 and fewer than 65 flashes in any one-second period (5.2.1 c)); all three must hold |
| Red flash | a change between a saturated red and a colour more than 0.2 away on the CIE 1976 UCS diagram (5.2.3 a)), with the same area and count as luminance flashes (5.2.3 b), c)) |
| Saturated red | a red share R/(R+G+B) of at least 0.8, in an informative annex (Annex E) |
| Regular pattern | a recommendation: more than eight light-dark pairs over more than 40% of the screen when still, more than five over more than 25% when it changes direction, oscillates, flashes or reverses contrast, stripes 20 cd/m2 or more apart with the darker below 160 cd/m2, for 0.5 s or more (5.3 a) to d)) |
| Extended flashing | more than 5 s may be a risk, with no limit (5.2.4) |
| Display for video | an informative annex gives the typical relation between signal voltage and screen luminance as a 31-row table (Annex F). It is the table of the Ofcom Guidance Notes that [ADR 0042](0042-photometric-model-per-standard-and-content-type.md) fits, row for row, including the rows at 234 mV and 631 mV |

What differs is numbering and wording. The rule set and its report still cite the draft: a pattern
failure names clause 5.3.1, which the 2016 text does not have, and the code cites the draft's
items and annex letters:

| 2014 draft | ISO 9241-391:2016 |
| --- | --- |
| 5.2.1 i), ii), iii) | 5.2.1 a), b), c) |
| 5.2.3 i), ii), iii) | 5.2.3 a), b), c) |
| 5.3.1, regular patterns | 5.3, with no subclause |
| Annex B, clinical aspects | Annex C |
| Annex C, saturated red | Annex E |
| Annex D, luminance against signal voltage | Annex F |
| Annex E, viewing environments | Annex D |
| Annex F, sample checklist | Annex G |
| none | Annex B, abbreviations |

The new material adds no limit and no exception: a paragraph in 5.1 says that meeting the
requirements does not rule out a reaction, a second note to 5.2.3 says a larger colour difference
can raise the response, 5.2.5 asks for a prior warning also when not every sequence can be checked,
and the second note to 5.3 says text can provoke highly photosensitive people when its spacing
forms such stripes. Nothing in the text
covers HDR content, frame rate, very fast flashes, the duration of one change or how the flash area
is measured, as in the draft.

Should the rule set cite the 2016 text and drop the provisional mark?

## Decision Drivers

* A user who looks up a failure in the standard must find the clause the report names.
* ADR 0009 ties the label to one condition, a check against the published text, and that check is
  done.
* A verdict must not change because of a renumbering: the analysis version stays 1 and every
  pinned verdict holds.
* Before the first release no compatibility is kept
  ([ADR 0318](0318-no-compatibility-with-an-earlier-seizurecheck-before-the-first-release.md)).
* The points the text leaves open stay interpretations with their own records; they are not what
  the label was for.

## Considered Options

* Cite ISO 9241-391:2016 and remove the provisional mark
* Cite the 2016 numbers and keep the mark until the second edition is published
* Cite the 2016 numbers and keep the report field, always false

## Decision Outcome

Chosen option: "Cite ISO 9241-391:2016 and remove the provisional mark", because the condition
ADR 0009 set is met and the rule set's numbers equal the published ones, so the mark would tell the
user something that is no longer true.

The rule set's name becomes "ISO 9241-391:2016" and its edition "first edition of 1 February 2016".
The command-line name stays `iso-9241-391`. A pattern failure names clause 5.3, and the code, the
specs and the docs cite the 2016 items and annexes. The `provisional` field of the rule set, of the
JSON report and of the schema goes, with the HTML note and the word after the summary's verdict,
because no other rule set used it and no release has shipped it. The digest of the text moves to
[ISO 9241-391:2016](../standards/iso-9241-391-2016.md).

### Consequences

* Good, because a pattern failure names a clause that exists in the published text.
* Good, because the report stops calling every ISO verdict provisional when its limits match the
  published text.
* Good, because the display model for SDR video now rests on ISO's own informative annex, which
  prints the table ADR 0042 uses.
* Bad, because the pinned digests that hold the clause or the rule set's name change: the ISO digest
  of the Trace results, the smoke report, the schema and the report digests of the real footage.
  No verdict moves.
* Neutral, because the second edition, in preparation, will need the same check when it is
  published.

### Confirmation

`crates/seizurecheck-core/tests/rule_set.rs` pins the name and the edition, and
`crates/seizurecheck-core/tests/pattern/rule_sets.rs` and `crates/seizurecheck-cli/tests/findings.rs`
pin clause 5.3. `crates/seizurecheck-cli/tests/cli.rs` checks that each summary line ends with the
verdict alone. The schema `crates/seizurecheck-report/schema/report.schema.json`, which its test
compares byte for byte with what the code writes, has no field for the mark. `git grep -i
provisional` finds the word only in decision records, their index in `docs/README.md`, archived
OpenSpec changes and the design interview of 2026-11-13.

## Pros and Cons of the Options

### Cite ISO 9241-391:2016 and remove the provisional mark

The code, the specs and the docs cite the 2016 clause numbers, and the provisional field, note and
summary word are deleted.

* Good, because the report and the standard agree on every clause number.
* Good, because the report keeps no field that is false for every rule set.
* Bad, because a user who saw the mark in an earlier build no longer sees it; nothing was released
  with it.

### Cite the 2016 numbers and keep the mark until the second edition is published

The citations move to 2016, and every ISO verdict stays provisional until the revision is out.

* Good, because the mark would also cover a change the second edition might bring.
* Bad, because the mark says the published text has not been read, which is false.
* Bad, because every standard can be revised; no other rule set carries a mark for that.

### Cite the 2016 numbers and keep the report field, always false

The citations move and the label goes, but the JSON keeps `provisional` with the value false.

* Good, because a reader of an earlier report finds the same field.
* Bad, because it is compatibility code before the first release, which ADR 0318 rules out, and a
  field that is always false tells the user nothing.

## More Information

* The digest of the text, with what it leaves undefined and the record that fills each gap:
  [ISO 9241-391:2016](../standards/iso-9241-391-2016.md).
* Records written before this one cite the draft's clause numbers and call the ISO rule set
  provisional, for example ADR 0093, ADR 0094, ADR 0160 and ADR 0237. Read their clause numbers
  with the map above. Those that cite a draft annex, ADR 0016, ADR 0042, ADR 0048, ADR 0334 and
  ADR 0339, carry a dated note with the 2016 letter. ADR 0160 restates the draft's 5.2.5; the 2016 text also asks for a prior
  warning when not every sequence can be checked, which changes nothing there, because warnings
  stay out of the verdict.
* Figure 2 of the 2016 text, an example flow chart, asks whether a change is more than 20 cd/m2,
  where 5.2.1 a) says 20 cd/m2 or more. The clause governs, as for the draft.
* Look at this record again when the second edition of ISO 9241-391 is published.
