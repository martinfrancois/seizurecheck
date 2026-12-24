# Design

## Context

Two counters whose detectors mostly find the same transitions keep one copy of the runs of each block
of 64 pixels. The second counter splits a block off at the first difference. Only the pass that
takes several detectors at once makes that comparison. Frames before the first colour, and the
first frame with a colour, don't go through that pass, so each counter there records for itself and
the sharing has to end.

It ended when the second counter had a transition or either one had runs already. A frame in
which only the first counter had its very first transition was missed. The next shared frame then
gave the second counter the first one's runs, which its histogram had never counted.

A second way to the same fault needs no first frame. Ofcom and ISO 9241-391 compare the leading edges
of nine frames. When a second holds fewer frames than that, their counter unpacks its runs to keep the
older ones, and the ITU-R counter doesn't. The second counter unpacked its own copy of the shared
blocks, which was out of date, and stayed marked as sharing.

A third place read the second counter's own copy too. A batch counts the balanced transitions of
a failure from the runs at an earlier frame. For widths that are a multiple of 64 it looked the shared
blocks up in the first counter, and for other widths it didn't.

## Goals / Non-Goals

Keep the results of a rule set the same alone and together. Keep the assertion on the histogram.

## Decisions

The sharing also ends when only the first counter has a transition. The second counter then starts
empty, as it is.

The sharing also ends before a frame in which either counter unpacks its runs. Each
place that relies on the sharing now also checks it. Copying runs stops the check when the two counters
don't hold them in the same layout, because the copy would be wrong or left out. The shared pass
stops when it takes only one of the two, and a batch that can't take both in one layout isn't
formed.

Splitting off every block and keeping the pair was the alternative. It saves nothing until the
blocks agree again, and frames in which both counters start already end the sharing.

The count of balanced transitions looks shared blocks up in the first counter at every width.

Two debug assertions asked for the runs of earlier frames where only those of the newest frame are
read. They now ask for what is read. Release builds don't have them.

## Risks / Trade-offs

A video that starts this way, or has a second of fewer than nine frames, loses the sharing of that
pair and takes a little longer. Before, it got no verdict or a wrong count.
