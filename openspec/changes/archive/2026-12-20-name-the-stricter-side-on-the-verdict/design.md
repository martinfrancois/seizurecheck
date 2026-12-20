## Context

Each failure lists in `rests_on` the interpretations whose lenient reading alone removes it. The
lenient readings seizurecheck evaluates differ in kind: some fill a point the text is silent on
with the reading under which more videos fail, some choose how to measure, and two leave out a
rule the text states.

## Goals / Non-Goals

**Goals:** the verdict line of a fail says when every failure rests on the stricter side of a
point the text is silent on, and names that reading.

**Non-Goals:** a third result; a change to a verdict, an exit code or the JSON report; naming the
lenient readings in the summary in any other case.

## Decisions

- The class belongs to the lenient reading, `LenientReading::takes_the_stricter_side`, a match
  with no wildcard, and `RuleSet::takes_the_stricter_side` applies it through `lenient_of`. A
  reading seizurecheck does not evaluate is never a stricter side, since no failure rests on it.
- The report's `Interpretation` carries the class in a field the JSON leaves out, so the HTML
  report and the summary can name it without the core.
- The words: "every failure rests on the stricter side seizurecheck takes where the text is
  silent:" and the reading by its applied reading with its identifier in parentheses, as ADR 0166
  names an interpretation. Two or more use "each of these stricter sides" and semicolons.
- The summary gives the words as a row of their own at the head of the rule set's block, before
  the failures, with an empty span column.

- Flashes that move and are left out of the failures, since a failure counted pixel by pixel covers
  their frames, can be other flashes. The core says so when they reach outside that failure's
  bounds, and the verdict then names nothing. ADR 0453 gives the limits of this.

## Risks / Trade-offs

- The summary carries one finding of the lenient readings, which ADR 0355 left to the reports.
  The finding is about the verdict itself, so it sits next to it.
