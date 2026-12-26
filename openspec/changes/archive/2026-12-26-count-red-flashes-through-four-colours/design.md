# Design

## Context

ADR 0291 keeps two colours per pixel. A colour that is a red transition from the second one, and not
from the turning point, starts the sequence again. The cycle of issue 374 does that in every round.
ADR 0500 decides to count a second time without that rule. The count of ADR 0291 is the reading with
breaks, the new one the unbroken reading.

## Decisions

### Follow only the pixels where the two readings differ

The two readings are the same until a pixel starts its sequence again. The detectors note such a
pixel with its state just before. From there on a list per band follows it under the
unbroken reading. The pixel leaves the list when both readings have the same turning point again and nothing
in the counting window parts them, or at a frame without light. Most videos never fill the list, so
they pay one test of an empty list per band and frame.

A second state for every pixel was the alternative. It needs 28 bytes a pixel and doubles the work on
every red picture.

### One list of transitions, with the differences behind it

The transitions of a frame go to the counts as one list. Where the unbroken reading differs, the list
has entries behind the ordinary ones that add, replace or remove a transition. The last entry says
whether there are any. The batches, the frame path and the deferred red check pass the same list on.

### The second count exists only while the readings differ

A count copies itself at the first difference that can matter and advances both copies. Once the last
difference has left the counting window, the two hold the same histories and the copy goes away.

### The deferred red check

The bounds of the deferred check of Ofcom and ISO 9241-391 hold for every sequence of transitions that
alternate, so they hold for both readings. The lists of colours it keeps contain every turning point
of the unbroken reading too. Its exact steps follow both.

## Risks / Trade-offs

A picture where every pixel starts again in every round holds a second state per pixel and a second set
of histories. ADR 0500 has the figures. The plain analysis of the tests follows both readings pixel by
pixel, with none of the code above.
