## Approach

`Distance` in the core is one length or a range. `ViewingCondition::stated` takes either, so callers
that pass a `Length` stay as they are. The rule sets' own windows use `Distance::nearest`.
`other_windows_of`, which lists the further windows of a stated screen, adds all windows of the
same screen seen from the farthest distance, each with the viewing condition its angles come from.
They become joined states like the
other fields of a stated screen (ADR 0445), so nothing after that step knows of the range.

`Band` already holds one figure of pixels per degree for each end. A range gives the two from its
two ends, as the default does.

The parser splits the value at `..` and reads each end with the parser of one distance, so each end
is refused in the same words.

## Risks

A range measures twice as many windows as one distance: four for WCAG 2.3.1 and six for the Trace
proposal. Runs without a range do no more work than before.
