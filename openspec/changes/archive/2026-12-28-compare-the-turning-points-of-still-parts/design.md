# Design

## Context

For the rule sets measured on the BT.1886 display, the analysis follows two sets of turning points for each
pixel. ITU-R BT.1702-3 and WCAG 2.3.1 use those with the limit: a change counts only when its darker state
is below 160 cd/m². NHK/JBA uses those without the limit. The Trace Center 2024 proposal has no count
between turning points, but a batch looks for its transitions within 66 ms only where the turning points
without the limit show a change. Ofcom and ISO 9241-391 are measured on Ofcom's curve and have a set of their
own, which this change does not touch.

Where the two sets are the same in a pixel, only the one with the limit is followed. A bit for each pixel
says where they differ.

Frames without colour are analysed one at a time. There each set is followed by itself and the bits are
not kept. The first batch has to set them from the two sets. It did so for the parts of the picture that
change in its first frame. For a part that rests it wrote "no difference". From then on the turning points
without the limit came from those with it. So NHK/JBA and Trace 2024 could be wrong, and the four other
rule sets were not.

## Decisions

The first batch compares the two sets in every part, with the comparison that the changed parts already
used.

Skipping the still parts and comparing each at its first change was the alternative. It needs one more
state for each part and a test of it at every frame.

## Risks / Trade-offs

The first batch reads the turning points of the still parts once. Later batches start with the bits of the
one before, so they pay nothing.
