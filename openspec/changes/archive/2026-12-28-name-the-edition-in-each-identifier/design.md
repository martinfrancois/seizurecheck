# Design

The identifier is one function in the core, `RuleSetId::as_str`, and the short name one field of each rule set. The
command, both reports, the self-test and the results of the release take them from there. The tests have them written out,
so that a change is noticed.

The message about an unknown identifier compared whether one text is part of the other, by letters and digits.
`wcag-2-3-1` isn't part of `wcag-2-2-sc-2-3-1`, so the rule set for WCAG has that name and its other two editions as
names beside the identifier. The beginning of these names and of a full name counts too, but no word from inside it,
such as `guideline`. A part ends where a word or a number ends, so `iso-9241-39` isn't a part of `iso-9241-391-2016`.
A number alone names nothing. To compare the letters and digits in order, with others between them, was tried. It took
`wcag-2.2.2`, another criterion, for `wcag-2-2-sc-2-3-1`.

The comparison with the previous release replaces the six old identifiers in the file it reads, before it compares
anything. The table with them goes once version 1.0.0 is out.
