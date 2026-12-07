---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Four rule sets judge regular patterns, and ITU-R's numbers fill the NHK/JBA rule

## Context and Problem Statement

martinfrancois decided that version 1 checks regular patterns
([ADR 0012](0012-regular-patterns-in-version-1.md)). The six texts differ in what they say:

- Ofcom Annex 1, paragraphs 5 and 5.1, is a rule with numbers: more than five light-dark pairs,
  more than 40% of the screen when stationary, more than 25% when changing.
- ITU-R BT.1702-3 Annex 1, Guideline 2, is a rule in words. The same numbers as Ofcom's are in
  Attachment 1 to Annex 1, which is informative.
- ISO 9241-391 (2014 draft), 5.3.1, is a recommendation with its own numbers: more than 8 pairs
  when stationary and more than 5 when changing, with the same two area limits.
- NHK/JBA rule 3 asks that regular patterns not occupy most of the screen. It has no number.
- WCAG 2.2 Success Criterion 2.3.1 and the Trace Center 2024 proposal have no pattern rule.

Which rule sets get a pattern check, and which limits does each one apply?

## Decision Drivers

* A rule set keeps the boundaries of its own text
  ([ADR 0017](0017-each-rule-set-keeps-its-own-boundaries.md)).
* A gap is filled in the order of the
  [four-step procedure](0015-four-step-procedure-for-interpretations.md): another standard's number
  comes before a tool maker's.
* A verdict should cover the whole standard
  ([ADR 0007](0007-definite-verdict-per-standard-and-version.md)).
* seizurecheck checks nothing a text does not ask for.

## Considered Options

* Ofcom and ISO only, the two texts with numbers in the rule itself
* ITU-R, Ofcom, ISO and NHK/JBA, with ITU-R's numbers for NHK/JBA
* ITU-R, Ofcom, ISO and NHK/JBA, with 30% of the screen for NHK/JBA
* All six rule sets, with borrowed numbers for WCAG and the Trace proposal

## Decision Outcome

Chosen option: "ITU-R, Ofcom, ISO and NHK/JBA, with ITU-R's numbers for NHK/JBA", because these
four texts restrict patterns, and step 1a of the procedure fills the one text without a number
from another standard.

| Rule set | Stripe pairs | Stationary | Changing | Source |
| --- | --- | --- | --- | --- |
| ITU-R BT.1702-3 | more than 5 | more than 40% of the frame | more than 25% | Annex 1, Guideline 2; Attachment 1 to Annex 1 |
| Ofcom Annex 1 | more than 5 | more than 40% | more than 25% | paragraphs 5 and 5.1 |
| ISO 9241-391 (provisional) | more than 8 when stationary, more than 5 when changing | more than 40% | more than 25% | 5.3.1 of the 2014 draft |
| NHK/JBA | more than 5 | more than 40% | more than 25% | rule 3; numbers from ITU-R by step 1a |
| WCAG 2.2, Trace 2024 | no pattern check | | | no clause |

- ITU-R. Guideline 2 is the rule. The numbers of the informative attachment are the standard's
  own, so they apply before any other source.
- NHK/JBA. "Most of the screen" is the gap. ITU-R BT.1702-3 gives a number for the same thing,
  the share of the screen a regular pattern may fill, and the NHK/JBA flash rules already line up
  with ITU-R's ([NHK/JBA digest](../standards/nhk-jba-2020.md)). NHK's detector of 1998 used 30%
  of the screen. Its authors call that value in-house and empirical. It is a tool maker's number
  (step 1c) and comes after a standard's (step 1a).
- ISO. A pattern that exceeds 5.3.1 is a failure of the provisional ISO rule set, and the failure
  says that the clause is a recommendation. ADR 0012 put the pattern rule inside the ISO verdict.
- WCAG and the Trace proposal. A result for either says that the text has no pattern rule. WCAG's
  exemption for fine balanced patterns belongs to its flash rule
  ([ADR 0055](0055-wcag-fine-balanced-patterns-by-a-block-and-balance-test.md)).

### Consequences

* Good, because four verdicts cover the pattern rule of their text.
* Good, because every number is a published one. seizurecheck adds none.
* Bad, because the NHK/JBA limit is another standard's number. A broadcaster who reads "most of
  the screen" as more than half would pass content that seizurecheck fails between 25% and 50%. The
  result names the interpretation.
* Bad, because an ISO verdict can fail on a clause that the draft words as a recommendation. The
  failure says so.
* Neutral, because a pattern between 25% and 40% that is stationary passes under all four.

### Confirmation

The [pattern model](../architecture/pattern-model.md#rule-sets) holds the table. The tests it
lists generate patterns with 5, 6, 8 and 9 stripe pairs and areas on both sides of 25% and 40%,
with an expected verdict per rule set.

## Pros and Cons of the Options

### Ofcom and ISO only, the two texts with numbers in the rule itself

ITU-R and NHK/JBA verdicts would cover flashes only and say that patterns were not assessed.

* Good, because no number crosses from one text to another.
* Bad, because ITU-R Guideline 2 and NHK/JBA rule 3 are rules, and their verdicts would leave
  them out.

### ITU-R, Ofcom, ISO and NHK/JBA, with ITU-R's numbers for NHK/JBA

Each of the four rule sets gets the limits in the table above.

* Good, because it follows the order of the procedure.
* Good, because NHK/JBA content is judged like ITU-R content, as it is for flashes.
* Bad, because the NHK/JBA text itself never states 25% or 40%.

### ITU-R, Ofcom, ISO and NHK/JBA, with 30% of the screen for NHK/JBA

NHK/JBA would fail any pattern over 30% of the frame, stationary or changing.

* Good, because the number comes from the broadcaster that co-wrote the guideline.
* Bad, because the paper calls the value in-house and empirical, and it belongs to a detector for
  standard definition from 1998.
* Bad, because the procedure ranks a tool maker's number below a standard's.

### All six rule sets, with borrowed numbers for WCAG and the Trace proposal

WCAG and the Trace proposal would fail on Ofcom's pattern limits.

* Good, because every result would mention patterns.
* Bad, because a WCAG or Trace verdict would fail on a limit its text does not have.

## More Information

The clauses were read in the published texts on 2026-11-14. ISO 9241-391 is restated in our own
words and never quoted. The measurements behind the method are in the
[pattern prototype](../research/pattern-prototype.md).

martinfrancois was not asked about this decision and was not told before it was made. It is on
the list for his review in the pull request that added this record.
